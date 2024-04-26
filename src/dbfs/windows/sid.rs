use std::ptr;

use dokan::{win32_ensure, OperationResult};
use winapi::{shared::minwindef, um::winnt};

use super::{get_sid_length_required, heapalloc::HeapAlloc};

#[repr(C)]
pub struct Sid {
    _ptr: [u8; 0],
}

impl Sid {    
    pub fn create_well_known_sid(sid_type: winnt::WELL_KNOWN_SID_TYPE) -> OperationResult<HeapAlloc<Sid>> {
        unsafe {
            let mut sid_len = get_sid_length_required(8) as u32;
            let new_sid: HeapAlloc<Sid> = unsafe { HeapAlloc::try_allocate(true, sid_len as usize).unwrap() };
        
            win32_ensure(
                winapi::um::securitybaseapi::CreateWellKnownSid(
                    sid_type,
                    ptr::null_mut(),
                    new_sid.as_ptr() as winnt::PSID,
                    &mut sid_len,
                ) == minwindef::TRUE   
            )?;

            Ok(new_sid)
        }
    }

    pub fn len(&self) -> usize {
        self._ptr.len()
    }
}
