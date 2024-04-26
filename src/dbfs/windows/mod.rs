use dokan_sys::DokanNtStatusFromWin32;
use winapi::shared::{minwindef::DWORD, ntdef::NTSTATUS};

pub mod acl;
pub mod attributes;
pub mod dbfshandler;
pub mod fileattributes;
pub mod heapalloc;
pub mod securitydescriptor;
pub mod sid;

mod SecurityDescriptor;

pub fn map_win32_error_to_ntstatus(error: DWORD) -> NTSTATUS {
	unsafe { DokanNtStatusFromWin32(error) }
}

pub fn get_sid_length_required(sub_auth_count: u8) -> usize {
    unsafe { winapi::um::securitybaseapi::GetSidLengthRequired(sub_auth_count) as usize }
}