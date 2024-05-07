use std::{ffi::c_void, os::windows::io::{AsRawHandle, OwnedHandle}};

#[derive(Debug)]
pub struct RequesterToken{
    ptr: *mut c_void,
}

impl RequesterToken {   
    pub fn from(handle: OwnedHandle) -> Self {
        Self { ptr: handle.as_raw_handle() }
    }

    pub fn as_ptr(&self) -> *mut c_void {
        self.ptr
    }
}

impl Clone for RequesterToken {
    fn clone(&self) -> Self {
        unsafe {
            Self {
                ptr: self.ptr,
            }
        }
    }
}

unsafe impl Sync for RequesterToken {}

unsafe impl Send for RequesterToken {}