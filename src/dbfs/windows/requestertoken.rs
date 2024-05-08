use std::os::windows::io::{AsRawHandle, OwnedHandle, RawHandle};

use winapi::shared::ntdef::HANDLE;

#[derive(Debug)]
pub struct RequesterToken{
    handle: OwnedHandle,
}

impl RequesterToken {   
    pub fn from(handle: OwnedHandle) -> Self {
        Self { handle }
    }

    pub fn as_raw_handle(&self) -> RawHandle {
        self.handle.as_raw_handle()
    }
}

impl Clone for RequesterToken {
    fn clone(&self) -> Self {
        Self {
            handle: OwnedHandle::try_clone(&self.handle).unwrap(),
        }
    }
}

unsafe impl Sync for RequesterToken {}

unsafe impl Send for RequesterToken {}