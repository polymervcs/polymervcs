use serde::{Deserialize, Serialize};
use winapi::um::winnt;

#[derive(Debug, Copy, Clone, Eq, PartialEq, Serialize, Deserialize)]
pub struct FileAttributes {
	pub value: u32,
}

impl FileAttributes {
	pub fn new(attributes: u32) -> Self {
		const SUPPORTED: u32 = winnt::FILE_ATTRIBUTE_ARCHIVE
			| winnt::FILE_ATTRIBUTE_HIDDEN
			| winnt::FILE_ATTRIBUTE_NOT_CONTENT_INDEXED
			| winnt::FILE_ATTRIBUTE_OFFLINE
			| winnt::FILE_ATTRIBUTE_READONLY
			| winnt::FILE_ATTRIBUTE_SYSTEM
			| winnt::FILE_ATTRIBUTE_TEMPORARY;
		
		Self {
			value: attributes & SUPPORTED,
		}
	}

	pub fn get_output(&self, is_directory: bool) -> u32 {
		let mut out = self.value;
		if is_directory {
			out |= winnt::FILE_ATTRIBUTE_DIRECTORY;
		}
		if out == 0 {
			out = winnt::FILE_ATTRIBUTE_NORMAL
		}
		out
	}
}