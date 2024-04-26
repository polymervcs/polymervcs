use std::{mem, ptr::{self, NonNull}};

use dokan::{win32_ensure, OperationResult};
use winapi::{
	ctypes::c_void, shared::{minwindef, ntdef, ntstatus::STATUS_INVALID_PARAMETER, winerror}, um::{errhandlingapi::GetLastError, heapapi, securitybaseapi, winnt::{self, PSECURITY_DESCRIPTOR}}
};

use crate::dbfs::windows::heapalloc::HeapAlloc;

use super::{acl::Acl, sid::Sid};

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
	pub fn default() -> OperationResult<HeapAlloc<Self>> {
		let owner_sid = Sid::create_well_known_sid(winnt::WinLocalSystemSid)?;
		let group_sid = Sid::create_well_known_sid(winnt::WinLocalSystemSid)?;
		let dacl = Acl::create_default_dacl()?;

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

			//First call to MakeSelfRelativeSD() will fail, but used to get allocation size
			let mut sd_len = 0;
			win32_ensure(
				securitybaseapi::MakeSelfRelativeSD(abs_desc_ptr, ptr::null_mut(), &mut sd_len)
				!= minwindef::TRUE && GetLastError() == winerror::ERROR_INSUFFICIENT_BUFFER,
			)?;

			let new_sd: HeapAlloc<SecurityDescriptor> = HeapAlloc::try_allocate(true, sd_len as usize).unwrap();
        
			win32_ensure(
				securitybaseapi::MakeSelfRelativeSD(
					abs_desc_ptr,
					new_sd.as_ptr() as PSECURITY_DESCRIPTOR,
					&mut sd_len
				) == minwindef::TRUE,
			)?;

			Ok(new_sd)
		}
	}

	pub fn new_from_raw(ptr: *mut c_void) -> Self {
		unsafe { 
			Self { ptr: NonNull::new(ptr as *mut _).unwrap(), }
		}        
    }

	pub fn new_inherited(
		parent: &SecurityDescriptor,
		creator: winnt::PSECURITY_DESCRIPTOR,
		token: ntdef::HANDLE,
		is_dir: bool
	) -> OperationResult<HeapAlloc<Self>> {
		unsafe {
			if !creator.is_null() && securitybaseapi::IsValidSecurityDescriptor(creator) == minwindef::FALSE
			{
				return Err(STATUS_INVALID_PARAMETER);
			}

			// Won't bother making a PrivateObjectSecurity struct
			// It's just used as a pointer here and immediately freed 
			let priv_desc = ptr::null_mut();
			win32_ensure(
				securitybaseapi::CreatePrivateObjectSecurity(
					parent.as_ptr() as *mut _,
					creator,
					priv_desc,
					is_dir as minwindef::BOOL,
					token,
					&FILE_GENERIC_MAPPING as *const _ as *mut _,
				) == minwindef::TRUE,
			)?;

			let len = securitybaseapi::GetSecurityDescriptorLength(*priv_desc) as usize;
			let new_sd: HeapAlloc<SecurityDescriptor> = HeapAlloc::try_allocate(true, len as usize).unwrap();
    
			securitybaseapi::DestroyPrivateObjectSecurity(priv_desc as *mut _);
			
			Ok(new_sd)
		}		
	}

	pub fn as_ptr(&self) -> *mut SecurityDescriptor {
        self.ptr.as_ptr()
    }
}

unsafe impl Sync for SecurityDescriptor {}

unsafe impl Send for SecurityDescriptor {}
