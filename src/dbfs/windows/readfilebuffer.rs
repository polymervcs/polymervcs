use std::{cmp::min, ptr};

use bytes::Buf;

#[derive(Debug, Clone)]
pub struct ReadFileBuffer {
    ptr: *mut u8,
    len: usize,
}

impl ReadFileBuffer {
    pub fn new(ptr: *mut u8, len: usize) -> Self {
		  Self { ptr, len }       
    }

    pub fn len(&self) -> usize {
      self.len
    }

    pub fn fill<T: Buf>(&self, src: &T, offset: usize) -> usize {
      let len = min(self.len(), src.remaining() - offset);
      let src_slice = &src.chunk()[offset..offset + len];
      unsafe {
        ptr::copy_nonoverlapping(src_slice.as_ptr(), self.ptr, self.len());
      }

      len
    }
}

unsafe impl Sync for ReadFileBuffer {}

unsafe impl Send for ReadFileBuffer {}