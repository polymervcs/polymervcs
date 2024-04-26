use std::borrow::{Borrow, BorrowMut};
use std::cmp::PartialEq;
use std::fmt;
use std::hash::Hash;
use std::io;
use std::ops::{Deref, DerefMut};
use std::ptr::{null_mut, NonNull};

use winapi::um::heapapi;
use winapi::um::minwinbase::{LMEM_FIXED, LMEM_ZEROINIT};

pub struct HeapAlloc<T> {
    ptr: NonNull<T>,
}

impl<T> HeapAlloc<T> {

    pub unsafe fn from_raw(ptr: NonNull<T>) -> Self {
        Self { ptr }
    }

    pub unsafe fn allocate() -> Self {
        Self::try_allocate(true, std::mem::size_of::<T>())
            .expect("HeapAlloc failed to allocate memory")
    }

    pub unsafe fn try_allocate(zeroed: bool, size: usize) -> io::Result<Self> {
        let flags = match zeroed {
            true => LMEM_FIXED | LMEM_ZEROINIT,
            false => LMEM_FIXED,
        };

        let ptr = heapapi::HeapAlloc(heapapi::GetProcessHeap(), flags, size);

        Ok(Self {
            ptr: NonNull::new(ptr as *mut _).ok_or_else(io::Error::last_os_error)?,
        })
    }

    pub fn as_ptr(&self) -> *mut T {
        self.ptr.as_ptr()
    }
}

impl<T> Drop for HeapAlloc<T> {
    fn drop(&mut self) {
        unsafe {
            heapapi::HeapFree(heapapi::GetProcessHeap(), LMEM_FIXED | LMEM_ZEROINIT, self.as_ptr() as *mut _);
        }
    }
}

impl<T> AsRef<T> for HeapAlloc<T> {
    fn as_ref(&self) -> &T {
        &*self
    }
}

impl<T> Deref for HeapAlloc<T> {
    type Target = T;

    fn deref(&self) -> &Self::Target {
        unsafe { self.ptr.as_ref() }
    }
}

impl<T> DerefMut for HeapAlloc<T> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        unsafe { self.ptr.as_mut() }
    }
}

impl<T: fmt::Display> fmt::Display for HeapAlloc<T> {
    fn fmt(&self, fmt: &mut fmt::Formatter) -> fmt::Result {
        self.deref().fmt(fmt)
    }
}

impl<T: fmt::Debug> fmt::Debug for HeapAlloc<T> {
    fn fmt(&self, fmt: &mut fmt::Formatter) -> fmt::Result {
        self.deref().fmt(fmt)
    }
}

impl<T> Hash for HeapAlloc<T>
where
    T: Hash,
{
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        self.deref().hash(state)
    }
}

impl<T> Borrow<T> for HeapAlloc<T> {
    fn borrow(&self) -> &T {
        self.deref()
    }
}

impl<T> BorrowMut<T> for HeapAlloc<T> {
    fn borrow_mut(&mut self) -> &mut T {
        self.deref_mut()
    }
}

impl<T> Eq for HeapAlloc<T> where T: Eq {}
impl<T, U> PartialEq<HeapAlloc<U>> for HeapAlloc<T>
where
    T: PartialEq<U>,
{
    fn eq(&self, other: &HeapAlloc<U>) -> bool {
        self.deref().eq(other.deref())
    }
}

unsafe impl<U: Send> Send for HeapAlloc<U> {}
unsafe impl<U: Sync> Sync for HeapAlloc<U> {}