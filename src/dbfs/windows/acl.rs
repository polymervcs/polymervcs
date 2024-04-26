use std::{mem, pin::Pin};

use dokan::{win32_ensure, OperationResult};
use winapi::{shared::minwindef, um::{securitybaseapi, winnt::{self, ACL_SIZE_INFORMATION}}};

use super::{heapalloc::{self, HeapAlloc}, sid::Sid};

#[repr(C)]
pub struct Acl {
    _ptr: winnt::PACL,
}

impl Acl {
    pub fn create_default_dacl() -> OperationResult<HeapAlloc<Self>> {
        let admins_sid = Sid::create_well_known_sid(winnt::WinBuiltinAdministratorsSid)?;
		let system_sid = Sid::create_well_known_sid(winnt::WinLocalSystemSid)?;
		let auth_sid = Sid::create_well_known_sid(winnt::WinAuthenticatedUserSid)?;
		let users_sid = Sid::create_well_known_sid(winnt::WinBuiltinUsersSid)?;

        let acl_len = mem::size_of::<winnt::ACL>()
			+ (mem::size_of::<winnt::ACCESS_ALLOWED_ACE>() - mem::size_of::<u32>()) * 4
			+ admins_sid.len()
			+ system_sid.len()
			+ auth_sid.len()
			+ users_sid.len();

        let acl: HeapAlloc<Acl> = unsafe { HeapAlloc::try_allocate(true, acl_len as usize).unwrap() };
        
        unsafe {
            win32_ensure(
                securitybaseapi::InitializeAcl(
                    acl.as_ptr() as winnt::PACL,
                    acl_len as u32,
                    winnt::ACL_REVISION as u32,
                ) == minwindef::TRUE,
            )?;
    
            let flags = (winnt::CONTAINER_INHERIT_ACE | winnt::OBJECT_INHERIT_ACE) as u32;
            win32_ensure(
                securitybaseapi::AddAccessAllowedAceEx(
                    acl.as_ptr() as winnt::PACL,
                    winnt::ACL_REVISION as u32,
                    flags,
                    winnt::FILE_ALL_ACCESS,
                    admins_sid.as_ptr() as winnt::PSID,
                ) == minwindef::TRUE,
            )?;
    
            win32_ensure(
                securitybaseapi::AddAccessAllowedAceEx(
                    acl.as_ptr() as winnt::PACL,
                    winnt::ACL_REVISION as u32,
                    flags,
                    winnt::FILE_ALL_ACCESS,
                    system_sid.as_ptr() as winnt::PSID,
                ) == minwindef::TRUE,
            )?;
    
            win32_ensure(
                securitybaseapi::AddAccessAllowedAceEx(
                    acl.as_ptr() as winnt::PACL,
                    winnt::ACL_REVISION as u32,
                    flags,
                    winnt::FILE_GENERIC_READ
                        | winnt::FILE_GENERIC_WRITE
                        | winnt::FILE_GENERIC_EXECUTE
                        | winnt::DELETE,
                    auth_sid.as_ptr() as winnt::PSID,
                ) == minwindef::TRUE,
            )?;
    
            win32_ensure(
                securitybaseapi::AddAccessAllowedAceEx(
                    acl.as_ptr() as winnt::PACL,
                    winnt::ACL_REVISION as u32,
                    flags,
                    winnt::FILE_GENERIC_READ | winnt::FILE_GENERIC_EXECUTE,
                    users_sid.as_ptr() as winnt::PSID,
                ) == minwindef::TRUE,
            )?;
        }

        Ok(acl)        
        
    }
}

unsafe impl Sync for Acl {}

unsafe impl Send for Acl {}
