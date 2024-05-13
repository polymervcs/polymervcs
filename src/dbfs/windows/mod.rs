use dokan::map_win32_error_to_ntstatus;
use winapi::um::errhandlingapi::GetLastError;

use crate::vcerror::VCError;

pub mod acl;
pub mod attributes;
pub mod dbfshandler;
pub mod fileattributes;
pub mod readfilebuffer;
pub mod securitydescriptor;
pub mod sid;
pub mod requestertoken;

pub fn win32_ensure(condition: bool) -> Result<(), VCError> {
	match condition {
		true => Ok(()),
		false => Err(VCError::VFSError(map_win32_error_to_ntstatus(unsafe { GetLastError() }))),
	}
}