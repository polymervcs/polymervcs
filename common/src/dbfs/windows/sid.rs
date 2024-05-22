use std::{mem, ptr};

use winapi::{shared::minwindef, um::winnt};

use crate::vcerror::VCError;

use super::win32_ensure;

pub fn create_well_known_sid(sid_type: winnt::WELL_KNOWN_SID_TYPE) -> Result<Box<[u8]>, VCError> {
    unsafe {
        let mut sid = vec![0u8; mem::size_of::<winnt::SID>() + mem::size_of::<u32>() * 7].into_boxed_slice();
        let mut len = sid.len() as u32;
        win32_ensure(
            winapi::um::securitybaseapi::CreateWellKnownSid(
                sid_type,
                ptr::null_mut(),
                sid.as_mut_ptr() as winnt::PSID,
                &mut len,
            ) == minwindef::TRUE   
        )?;

        Ok(sid)
    }
}
