use core::slice;
use std::{ffi::OsString, mem, os::windows::ffi::OsStringExt, pin::Pin, ptr::{self, null_mut}};

use bitflags::bitflags;
use dokan::map_win32_error_to_ntstatus;
use winapi::{
	ctypes::c_void, shared::{minwindef::{self}, ntstatus::STATUS_INVALID_PARAMETER, sddl::{ConvertSecurityDescriptorToStringSecurityDescriptorW, ConvertStringSecurityDescriptorToSecurityDescriptorW, SDDL_REVISION_1}, winerror}, um::{errhandlingapi::GetLastError, heapapi, securitybaseapi, winbase::LocalFree, winnt::{self, *}}
};
use std::os::windows::ffi::OsStrExt;

use crate::vcerror::VCError;

use super::{acl::create_default_dacl, requestertoken::RequesterToken, sid::create_well_known_sid, win32_ensure};

const FILE_GENERIC_MAPPING: winnt::GENERIC_MAPPING = winnt::GENERIC_MAPPING {
	GenericRead: winnt::FILE_GENERIC_READ,
	GenericWrite: winnt::FILE_GENERIC_WRITE,
	GenericExecute: winnt::FILE_GENERIC_EXECUTE,
	GenericAll: winnt::FILE_ALL_ACCESS,
};

#[derive(Debug)]
struct PrivateObjectSecurity {
	value: winnt::PSECURITY_DESCRIPTOR,
}

impl PrivateObjectSecurity {
	unsafe fn from_raw(ptr: winnt::PSECURITY_DESCRIPTOR) -> Self {
		Self { value: ptr }
	}
}

impl Drop for PrivateObjectSecurity {
	fn drop(&mut self) {
		unsafe {
			securitybaseapi::DestroyPrivateObjectSecurity(&mut self.value);
		}
	}
}


#[derive(Debug, Clone)]
pub struct SecurityDescriptor {
	desc_ptr: winnt::PSECURITY_DESCRIPTOR,
	pub created_from_external_ptr: bool,
}

impl SecurityDescriptor {
	pub fn default() -> Result<Self, VCError> {
		let owner_sid = Pin::new(create_well_known_sid(winnt::WinLocalSystemSid)?);
		let group_sid = Pin::new(create_well_known_sid(winnt::WinLocalSystemSid)?);
		let dacl = Pin::new(create_default_dacl()?);

		unsafe {
			let mut abs_desc = mem::zeroed::<winnt::SECURITY_DESCRIPTOR>();
			let abs_desc_ptr = &mut abs_desc as *mut _ as winnt::PSECURITY_DESCRIPTOR;

			win32_ensure(
				securitybaseapi::InitializeSecurityDescriptor(
					abs_desc_ptr,
					winnt::SECURITY_DESCRIPTOR_REVISION,
				) == minwindef::TRUE,
			)?;

			win32_ensure(
				securitybaseapi::SetSecurityDescriptorOwner(
					abs_desc_ptr,
					owner_sid.as_ptr() as winnt::PSID,
					minwindef::FALSE,
				) == minwindef::TRUE,
			)?;

			win32_ensure(
				securitybaseapi::SetSecurityDescriptorGroup(
					abs_desc_ptr,
					group_sid.as_ptr() as winnt::PSID,
					minwindef::FALSE,
				) == minwindef::TRUE,
			)?;

			win32_ensure(
				securitybaseapi::SetSecurityDescriptorDacl(
					abs_desc_ptr,
					minwindef::TRUE,
					dacl.as_ptr() as winnt::PACL,
					minwindef::FALSE,
				) == minwindef::TRUE,
			)?;

			let mut len = 0;
			let ret = securitybaseapi::MakeSelfRelativeSD(abs_desc_ptr, ptr::null_mut(), &mut len);
			let err = GetLastError();
			if ret != minwindef::FALSE || err != winerror::ERROR_INSUFFICIENT_BUFFER {
				return Err(VCError::VFSError(map_win32_error_to_ntstatus(err)));
			}

			let heap = heapapi::GetProcessHeap();
			win32_ensure(!heap.is_null())?;

			let buf = heapapi::HeapAlloc(heap, 0, len as usize);
			win32_ensure(!buf.is_null())?;

			win32_ensure(
				securitybaseapi::MakeSelfRelativeSD(
					abs_desc_ptr,
					buf, 
					&mut len
				) == minwindef::TRUE,
			)?;

			let res = Self { desc_ptr: buf, created_from_external_ptr: false };
			win32_ensure(res.is_valid())?;

			Ok(res)
		}
	}

	pub fn new_from_raw(ptr: *mut c_void) -> Self {
		Self { desc_ptr: ptr, created_from_external_ptr: true, }       
    }

	pub fn new_inherited(
		parent: SecurityDescriptor,
		creator: SecurityDescriptor,
		token: RequesterToken,
		is_dir: bool
	) -> Result<Self, VCError> {
		unsafe {
			if !creator.is_null() && !creator.is_valid() {
				return Err(VCError::VFSError(STATUS_INVALID_PARAMETER));
			}

			let mut priv_desc = ptr::null_mut();

			win32_ensure(
				securitybaseapi::CreatePrivateObjectSecurity(
					parent.desc_ptr,
					creator.desc_ptr,
					&mut priv_desc,
					is_dir as minwindef::BOOL,
					token.as_raw_handle(),
					&FILE_GENERIC_MAPPING as *const _ as *mut _,
				) == minwindef::TRUE
			)?;

			let priv_desc = PrivateObjectSecurity::from_raw(priv_desc);

			let heap = heapapi::GetProcessHeap();
			win32_ensure(!heap.is_null())?;

			let len = securitybaseapi::GetSecurityDescriptorLength(priv_desc.value) as usize;
			let buf = heapapi::HeapAlloc(heap, 0, len);
			win32_ensure(!buf.is_null())?;

			ptr::copy_nonoverlapping(priv_desc.value as *const u8, buf as *mut _, len);
			Ok(Self { desc_ptr: buf, created_from_external_ptr: parent.created_from_external_ptr })
		}	
	}

	pub fn is_null(&self) -> bool {
		self.desc_ptr.is_null()
	}

	pub fn is_valid(&self) -> bool {
		unsafe {
			securitybaseapi::IsValidSecurityDescriptor(self.desc_ptr) == minwindef::TRUE
		}		
	}

	pub fn new_from_str(str: String) -> Result<Self, VCError>{
		let mut buffer: Vec<u16> = OsString::from(str).as_os_str().encode_wide().collect();
		buffer.push(0);
		let mut sd_ptr = null_mut();

		unsafe {
			win32_ensure(
				ConvertStringSecurityDescriptorToSecurityDescriptorW(
					buffer.as_ptr(),
					SDDL_REVISION_1.into(),
					&mut sd_ptr,
					null_mut(),
				) == minwindef::TRUE
			)?;

			Ok(Self {
				desc_ptr: sd_ptr, created_from_external_ptr: false,
			})		
		}		
	}

	
	pub fn to_str(&self) -> String {
		unsafe {
			let mut buf_ptr: *mut u16 = null_mut();
			let mut buf_len: u32 = 0;

			ConvertSecurityDescriptorToStringSecurityDescriptorW(
				self.desc_ptr as *mut c_void,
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
	) -> Result<u32, VCError> {
		unsafe {
			let len = securitybaseapi::GetSecurityDescriptorLength(self.desc_ptr);
			if len > sec_desc_len {
				return Ok(len);
			}

			let mut ret_len = 0;
			win32_ensure(
				securitybaseapi::GetPrivateObjectSecurity(
					self.desc_ptr,
					sec_info,
					sec_desc,
					sec_desc_len,
					&mut ret_len,
				) == minwindef::TRUE,
			)?;

			Ok(len)
		}
	}
}

impl Drop for SecurityDescriptor {
	fn drop(&mut self) {
		unsafe {
			if !self.created_from_external_ptr {
				heapapi::HeapFree(heapapi::GetProcessHeap(), 0, self.desc_ptr);
			}
		}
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
