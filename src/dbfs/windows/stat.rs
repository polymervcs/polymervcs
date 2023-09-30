use std::{time::SystemTime, sync::{Arc, Weak}, collections::HashMap};

use tokio::sync::RwLock;

use super::{altstream::AltStream, entry::{DirEntry, EntryName}, security::SecurityDescriptor, attributes::Attributes};

#[derive(Debug)]
pub struct Stat {
	pub id: u64,
	pub attrs: Attributes,
	pub ctime: SystemTime,
	pub mtime: SystemTime,
	pub atime: SystemTime,
	pub sec_desc: SecurityDescriptor,
	pub handle_count: u32,
	pub delete_pending: bool,
	pub parent: Weak<DirEntry>,
	pub alt_streams: HashMap<EntryName, Arc<RwLock<AltStream>>>,
}