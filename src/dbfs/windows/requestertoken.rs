use std::os::windows::io::{AsRawHandle, OwnedHandle};

use winapi::ctypes::c_void;

#[derive(Debug)]
pub struct RequesterToken {
    ptr: OwnedHandle
}

impl RequesterToken {
    pub fn from(handle: Option<OwnedHandle>) -> Self {
        Self { 
            ptr: handle.unwrap().try_clone().unwrap()
        }
    }

    pub fn as_ptr(&self) -> *mut c_void {
		unsafe {
			self.ptr.as_raw_handle()
		}        
    }
}

impl Clone for RequesterToken {
    fn clone(&self) -> Self {
        Self { ptr: self.ptr.try_clone().unwrap() }
    }
}