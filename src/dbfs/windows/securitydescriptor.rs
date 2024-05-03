use core::slice;
use std::{ffi::OsString, mem, os::windows::ffi::OsStringExt, ptr::{self, null_mut, NonNull}};

use bitflags::bitflags;
use dokan::{win32_ensure, OperationResult};
use winapi::{
	ctypes::c_void, shared::{minwindef, ntdef, ntstatus::STATUS_INVALID_PARAMETER, sddl::{ConvertSecurityDescriptorToStringSecurityDescriptorW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1}}, um::{securitybaseapi, winbase::LocalFree, winnt::{self, *}}
};
use std::os::windows::ffi::OsStrExt;

use crate::{dbfs::windows::heapalloc::HeapAlloc, vcerror::VCError};

use super::{acl::Acl, requestertoken::RequesterToken, sid::Sid};

const FILE_GENERIC_MAPPING: winnt::GENERIC_MAPPING = winnt::GENERIC_MAPPING {
	GenericRead: winnt::FILE_GENERIC_READ,
	GenericWrite: winnt::FILE_GENERIC_WRITE,
	GenericExecute: winnt::FILE_GENERIC_EXECUTE,
	GenericAll: winnt::FILE_ALL_ACCESS,
};

#[derive(Debug, Clone)]
pub struct SecurityDescriptor {
	ptr: NonNull<SecurityDescriptor>
}

impl SecurityDescriptor {
	pub fn default() -> HeapAlloc<Self> {
		let owner_sid = Sid::create_well_known_sid(winnt::WinLocalSystemSid).unwrap();
		let group_sid = Sid::create_well_known_sid(winnt::WinLocalSystemSid).unwrap();
		let dacl = Acl::create_default_dacl().unwrap();

		unsafe {
			let mut abs_desc = mem::zeroed::<winnt::SECURITY_DESCRIPTOR>();
			let abs_desc_ptr = &mut abs_desc as *mut _ as winnt::PSECURITY_DESCRIPTOR;

			securitybaseapi::InitializeSecurityDescriptor(
				abs_desc_ptr,
				winnt::SECURITY_DESCRIPTOR_REVISION,
			);

			securitybaseapi::SetSecurityDescriptorOwner(
				abs_desc_ptr,
				owner_sid.as_ptr() as winnt::PSID,
				minwindef::FALSE,
			);

			securitybaseapi::SetSecurityDescriptorGroup(
				abs_desc_ptr,
				group_sid.as_ptr() as winnt::PSID,
				minwindef::FALSE,
			);

			securitybaseapi::SetSecurityDescriptorDacl(
				abs_desc_ptr,
				minwindef::TRUE,
				dacl.as_ptr() as winnt::PACL,
				minwindef::FALSE,
			);

			//First call to MakeSelfRelativeSD() will fail, but used to get allocation size
			let mut sd_len = 0;
			securitybaseapi::MakeSelfRelativeSD(abs_desc_ptr, ptr::null_mut(), &mut sd_len);

			let new_sd: HeapAlloc<SecurityDescriptor> = HeapAlloc::try_allocate(true, sd_len as usize).unwrap();
        
			securitybaseapi::MakeSelfRelativeSD(
				abs_desc_ptr,
				new_sd.as_ptr() as PSECURITY_DESCRIPTOR,
				&mut sd_len
			);

			new_sd
		}
	}

	pub fn new_from_raw(ptr: *mut c_void) -> Self {
		Self { ptr: NonNull::new(ptr as *mut _).unwrap(), }       
    }

	pub fn new_inherited(
		parent: &SecurityDescriptor,
		creator: &SecurityDescriptor,
		token: &RequesterToken,
		is_dir: bool
	) -> Result<HeapAlloc<Self>, VCError> {
		unsafe {
			let parent = parent.as_ptr() as *mut _;
			let creator = creator.as_ptr() as *mut _;

			if securitybaseapi::IsValidSecurityDescriptor(creator) == minwindef::FALSE
			{
				return Err(VCError::VFSError(STATUS_INVALID_PARAMETER));
			}

			// Won't bother making a PrivateObjectSecurity struct
			// It's just used as a pointer here and immediately freed 
			let priv_desc = ptr::null_mut();
			securitybaseapi::CreatePrivateObjectSecurity(
				parent,
				creator,
				priv_desc,
				is_dir as minwindef::BOOL,
				token.as_ptr(),
				&FILE_GENERIC_MAPPING as *const _ as *mut _,
			);

			let len = securitybaseapi::GetSecurityDescriptorLength(*priv_desc) as usize;
			let new_sd: HeapAlloc<SecurityDescriptor> = HeapAlloc::try_allocate(true, len as usize).unwrap();
    
			securitybaseapi::DestroyPrivateObjectSecurity(priv_desc as *mut _);
			
			Ok(new_sd)
		}		
	}

	pub fn new_from_str(str: String) -> HeapAlloc<Self>{
		let mut buffer: Vec<u16> = OsString::from(str).as_os_str().encode_wide().collect();
		buffer.push(0);
		let mut sd_ptr = null_mut();

		unsafe {
			ConvertStringSecurityDescriptorToSecurityDescriptorW(
				buffer.as_ptr(),
				SDDL_REVISION_1.into(),
				&mut sd_ptr,
				null_mut(),
			);

			let sd_ptr = NonNull::new(sd_ptr as *mut _).unwrap();
			HeapAlloc::from_raw(sd_ptr)
		}		
	}

	pub fn to_str(&self) -> String {
		unsafe {
			let mut buf_ptr: *mut u16 = null_mut();
			let mut buf_len: u32 = 0;

			ConvertSecurityDescriptorToStringSecurityDescriptorW(
				self.ptr.as_ptr() as *mut c_void,
				SDDL_REVISION_1.into(),
				SecurityInformation::all().bits(),
				&mut buf_ptr,
				&mut buf_len,
			);

			let slice = slice::from_raw_parts(buf_ptr, buf_len as usize);
			let vec = &slice.iter().cloned().take_while(|&n| n != 0).collect::<Vec<u16>>();
			let string = OsString::from_wide(vec).into_string().unwrap();

			LocalFree(buf_ptr as *mut _);

			string
		}
	}

	pub fn copy_to_buffer(
		&self,
		sec_info: winnt::SECURITY_INFORMATION,
		sec_desc: winnt::PSECURITY_DESCRIPTOR,
		sec_desc_len: u32,
	) -> OperationResult<u32> {
		unsafe {
			
			let ptr = self.as_ptr() as *mut _;
			
			let len = securitybaseapi::GetSecurityDescriptorLength(ptr);
			if len > sec_desc_len {
				return Ok(len);
			}

			let mut ret_len = 0;
			win32_ensure(
				securitybaseapi::GetPrivateObjectSecurity(
					ptr,
					sec_info,
					sec_desc,
					sec_desc_len,
					&mut ret_len,
				) == minwindef::TRUE,
			)?;

			Ok(len)
		}
	}

	pub fn as_ptr(&self) -> *mut SecurityDescriptor {
        self.ptr.as_ptr()
    }
}

unsafe impl Sync for SecurityDescriptor {}

unsafe impl Send for SecurityDescriptor {}

bitflags! {
    /// See [MSDN](https://docs.microsoft.com/en-us/windows/win32/secauthz/security-information).
    pub struct SecurityInformation: u32 {
        const Attribute = ATTRIBUTE_SECURITY_INFORMATION;
        const Backup = BACKUP_SECURITY_INFORMATION;
        const Dacl = DACL_SECURITY_INFORMATION;
        const Group = GROUP_SECURITY_INFORMATION;
        const Label = LABEL_SECURITY_INFORMATION;
        const Owner = OWNER_SECURITY_INFORMATION;
        const ProtectedDacl = PROTECTED_DACL_SECURITY_INFORMATION;
        const ProtectedSacl = PROTECTED_SACL_SECURITY_INFORMATION;
        const Sacl = SACL_SECURITY_INFORMATION;
        const Scope = SCOPE_SECURITY_INFORMATION;
        const UnprotectedDacl = UNPROTECTED_DACL_SECURITY_INFORMATION;
        const UnprotectedSacl = UNPROTECTED_SACL_SECURITY_INFORMATION;
    }
}
