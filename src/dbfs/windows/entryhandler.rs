use std::{time::SystemTime, sync::{Arc, atomic::AtomicBool, RwLock, Mutex}};

use super::{entry::Entry, altstream::AltStream};

#[derive(Debug)]
pub struct EntryHandle {
	pub entry: Entry,
	pub alt_stream: RwLock<Option<Arc<RwLock<AltStream>>>>,
	pub mtime_delayed: Mutex<Option<SystemTime>>,
	pub atime_delayed: Mutex<Option<SystemTime>>,
	pub ctime_enabled: AtomicBool,
	pub mtime_enabled: AtomicBool,
	pub atime_enabled: AtomicBool,
}