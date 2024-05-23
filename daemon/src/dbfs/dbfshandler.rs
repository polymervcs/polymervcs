use std::{env, sync::Arc};

use atomic_take::AtomicTake;
use bytes::Bytes;
use common::{dbfs::windows::{readfilebuffer::ReadFileBuffer, requestertoken::RequesterToken, securitydescriptor::SecurityDescriptor}, vcerror::VCError};
use dokan::{CreateFileInfo, FileInfo, FileSystemHandler, OperationInfo, VolumeInfo};
use tokio::sync::{broadcast::Sender, oneshot};
use widestring::U16CString;

use winapi::{shared::ntdef::NTSTATUS, um::winnt};

use crate::{
	appmessage::AppMessage,
	//dbfs::windows::securitydescriptor::SecurityDescriptor,
};

use super::filesystemmessage::FilesystemMessage;

#[derive(Debug)]
pub struct DbFsHandler {
	tx: Sender<AppMessage>,
}

impl DbFsHandler {
	pub fn new(tx: Sender<AppMessage>) -> Result<Self, VCError> {						
		Ok(Self {
			tx,
		})
	}
}

impl<'c, 'h: 'c> FileSystemHandler<'c, 'h> for DbFsHandler {
    type Context = ();

    fn create_file(
		&'h self,
		file_name: &widestring::U16CStr,
		security_context: &dokan_sys::DOKAN_IO_SECURITY_CONTEXT,
		desired_access: winapi::um::winnt::ACCESS_MASK,
		file_attributes: u32,
		share_access: u32,
		create_disposition: u32,
		create_options: u32,
		info: &mut dokan::OperationInfo<'c, 'h, Self>,
	) -> dokan::OperationResult<dokan::CreateFileInfo<Self::Context>> {
		
		let path = file_name.to_string().unwrap();
		let security_descriptor = SecurityDescriptor::new_from_raw(security_context.AccessState.SecurityDescriptor);
		let requester_token = RequesterToken::from(info.requester_token().unwrap());

		let (response_tx, response_rx) = oneshot::channel();
		
		self.tx.send(AppMessage::Filesystem(FilesystemMessage::Createfile {
			responder: Arc::new(AtomicTake::new(response_tx)),
			path,
			security_descriptor,
			desired_access,
			file_attributes,
			share_access,
			create_disposition,
			create_options,
			requester_token,
		})).unwrap();

		match response_rx.blocking_recv() {
			Ok(res) => match res {
				Ok(cfi) => Ok(cfi),
				Err(err) => match err {
					VCError::VFSError(ntstatus) => {
						eprintln!("{ntstatus}");
						Err(ntstatus)
					},
					_ => Ok(CreateFileInfo {
						context: (),
						is_dir: false,
						new_file_created: false,
					}),					
				},
			},
			Err(err) =>{
				eprintln!("{err}");
				Ok(CreateFileInfo {
					context: (),
					is_dir: false,
					new_file_created: false,
				})
			},
		}
	}

	fn cleanup(
		&'h self,
		file_name: &widestring::U16CStr,
		info: &OperationInfo<'c, 'h, Self>,
		_context: &'c Self::Context,
	) {
		let (response_tx, response_rx) = oneshot::channel();
		self.tx.send(AppMessage::Filesystem(FilesystemMessage::Cleanup {
			responder: Arc::new(AtomicTake::new(response_tx)),
			path: file_name.to_string().unwrap(),
			delete: info.delete_on_close(),
		})).unwrap();

		response_rx.blocking_recv().unwrap().unwrap();
	}

    fn close_file(
		&'h self,
		file_name: &widestring::U16CStr,
		_info: &dokan::OperationInfo<'c, 'h, Self>,
		_context: &'c Self::Context,
	) {
		let (response_tx, response_rx) = oneshot::channel();
		self.tx.send(AppMessage::Filesystem(FilesystemMessage::CloseFile {
			responder: Arc::new(AtomicTake::new(response_tx)),
			path: file_name.to_string().unwrap()
		})).unwrap();

		response_rx.blocking_recv().unwrap().unwrap();
	}

    fn read_file(
		&'h self,
		file_name: &widestring::U16CStr,
		offset: i64,
		buffer: &mut [u8],
		_info: &dokan::OperationInfo<'c, 'h, Self>,
		_context: &'c Self::Context,
	) -> dokan::OperationResult<u32> {
		let offset = offset as usize;
		
		let (response_tx, response_rx) = oneshot::channel();
		self.tx.send(AppMessage::Filesystem(FilesystemMessage::ReadFile {
			responder: Arc::new(AtomicTake::new(response_tx)),
			path: file_name.to_string().unwrap(),
			read_file_bufffer: ReadFileBuffer::new(buffer.as_mut_ptr(), buffer.len()),
			offset: offset
		})).unwrap();

		return match response_rx.blocking_recv().unwrap() {
			Ok(bytes) => Ok(bytes as u32),
			Err(err) => match err {
				VCError::CommitError(err) => {
					eprint!("{}", err);
					panic!()
				},
				VCError::DatabaseError(err) => {
					eprint!("{}", err);
					panic!()
				},
				VCError::VFSError(err) => {
					eprint!("{}", err);
					Err(err)
				},
			}
		}
	}

    fn write_file(
		&'h self,
		file_name: &widestring::U16CStr,
		offset: i64,
		buffer: &[u8],
		_info: &dokan::OperationInfo<'c, 'h, Self>,
		_context: &'c Self::Context,
	) -> dokan::OperationResult<u32> {
		let (response_tx, response_rx) = oneshot::channel();
		self.tx.send(AppMessage::Filesystem(FilesystemMessage::WriteFile {
			responder: Arc::new(AtomicTake::new(response_tx)),
			path: file_name.to_string().unwrap(),
			buffer: Bytes::copy_from_slice(buffer),
			offset: offset as usize
		})).unwrap();

		return match response_rx.blocking_recv().unwrap() {
			Ok(len) => Ok(len as u32),
			Err(err) => match err {
				VCError::CommitError(err) => {
					eprint!("{}", err);
					panic!()
				},
				VCError::DatabaseError(err) => {
					eprint!("{}", err);
					panic!()
				},
				VCError::VFSError(err) => {
					eprint!("{}", err);
					Err(err)
				},
			}
		}
	}

    fn flush_file_buffers(
		&'h self,
		_file_name: &widestring::U16CStr,
		_info: &dokan::OperationInfo<'c, 'h, Self>,
		_context: &'c Self::Context,
	) -> dokan::OperationResult<()> {
		Ok(())
	}

    fn get_file_information(
		&'h self,
		file_name: &widestring::U16CStr,
		_info: &dokan::OperationInfo<'c, 'h, Self>,
		_context: &'c Self::Context,
	) -> dokan::OperationResult<FileInfo> {
		let (response_tx, response_rx) = oneshot::channel();

		self.tx.send(AppMessage::Filesystem(FilesystemMessage::GetFileInfo {
			responder: Arc::new(AtomicTake::new(response_tx)),
			path: file_name.to_string().unwrap()
		})).unwrap();

		return match response_rx.blocking_recv().unwrap() {
			Ok(file_info) => Ok(file_info),
			Err(err) => match err {
				VCError::CommitError(err) => {
					eprint!("{}", err);
					panic!()
				},
				VCError::DatabaseError(err) => {
					eprint!("{}", err);
					panic!()
				},
				VCError::VFSError(err) => {
					eprint!("{}", err);
					Err(err)
				},
			}
		}
	}

    fn find_files(
		&'h self,
		file_name: &widestring::U16CStr,
		mut fill_find_data: impl FnMut(&dokan::FindData) -> dokan::FillDataResult,
		_info: &dokan::OperationInfo<'c, 'h, Self>,
		_context: &'c Self::Context,
	) -> dokan::OperationResult<()> {
		let (response_tx, response_rx) = oneshot::channel();

		self.tx.send(AppMessage::Filesystem(FilesystemMessage::FindFiles {
			responder: Arc::new(AtomicTake::new(response_tx)),
			path: file_name.to_string().unwrap()
		})).unwrap();

		let children = response_rx.blocking_recv().unwrap().unwrap();

		for child in children {
			let _ = fill_find_data(&child);
		}

		Ok(())
	}

	fn set_file_attributes(
		&'h self,
		file_name: &widestring::U16CStr,
		file_attributes: u32,
		_info: &dokan::OperationInfo<'c, 'h, Self>,
		_context: &'c Self::Context,
	) -> dokan::OperationResult<()> {
		let (response_tx, response_rx) = oneshot::channel();

		self.tx.send(AppMessage::Filesystem(FilesystemMessage::SetFileAttributes {
			responder: Arc::new(AtomicTake::new(response_tx)),
			path: file_name.to_string().unwrap(),
			file_attributes
		})).unwrap();

		let file_info = response_rx.blocking_recv().unwrap().unwrap();
		Ok(file_info)
	}

	fn set_file_time(
		&'h self,
		file_name: &widestring::U16CStr,
		_creation_time: dokan::FileTimeOperation,
		_last_access_time: dokan::FileTimeOperation,
		_last_write_time: dokan::FileTimeOperation,
		_info: &dokan::OperationInfo<'c, 'h, Self>,
		_context: &'c Self::Context,
	) -> dokan::OperationResult<()> {
		let (response_tx, response_rx) = oneshot::channel();

		self.tx.send(AppMessage::Filesystem(FilesystemMessage::SetFileTime {
			responder: Arc::new(AtomicTake::new(response_tx)),
			path: file_name.to_string().unwrap()
		})).unwrap();

		response_rx.blocking_recv().unwrap().unwrap();

		Ok(())
	}

    fn delete_file(
		&'h self,
		file_name: &widestring::U16CStr,
		_info: &dokan::OperationInfo<'c, 'h, Self>,
		_context: &'c Self::Context,
	) -> dokan::OperationResult<()> {
		let (response_tx, response_rx) = oneshot::channel();

		self.tx.send(AppMessage::Filesystem(FilesystemMessage::DeleteFile {
			responder: Arc::new(AtomicTake::new(response_tx)),
			path: file_name.to_string().unwrap()
		})).unwrap();

		response_rx.blocking_recv().unwrap().unwrap();

		Ok(())
	}

    fn delete_directory(
		&'h self,
		file_name: &widestring::U16CStr,
		_info: &dokan::OperationInfo<'c, 'h, Self>,
		_context: &'c Self::Context,
	) -> dokan::OperationResult<()> {
		let (response_tx, response_rx) = oneshot::channel();

		self.tx.send(AppMessage::Filesystem(FilesystemMessage::DeleteDirectory {
			responder: Arc::new(AtomicTake::new(response_tx)),
			path: file_name.to_string().unwrap()
		})).unwrap();

		response_rx.blocking_recv().unwrap().unwrap();

		Ok(())
	}

    fn move_file(
		&'h self,
		file_name: &widestring::U16CStr,
		new_file_name: &widestring::U16CStr,
		replace_if_existing: bool,
		_info: &dokan::OperationInfo<'c, 'h, Self>,
		_context: &'c Self::Context,
	) -> dokan::OperationResult<()> {
		let (response_tx, response_rx) = oneshot::channel();

		self.tx.send(AppMessage::Filesystem(FilesystemMessage::MoveFile {
			responder: Arc::new(AtomicTake::new(response_tx)),
			file_name: file_name.to_string().unwrap(),
			new_file_name: new_file_name.to_string().unwrap(),
			replace_if_existing,
		})).unwrap();

		return match response_rx.blocking_recv().unwrap() {
			Ok(_) => Ok(()),
			Err(err) => if let VCError::VFSError(num) = err {
				Err(num as NTSTATUS)
			} else {
				Ok(())
			}
		}
	}

    fn set_end_of_file(
		&'h self,
		file_name: &widestring::U16CStr,
		offset: i64,
		_info: &dokan::OperationInfo<'c, 'h, Self>,
		_context: &'c Self::Context,
	) -> dokan::OperationResult<()> {
		let (response_tx, response_rx) = oneshot::channel();

		self.tx.send(AppMessage::Filesystem(FilesystemMessage::SetEndOfFile {
			responder: Arc::new(AtomicTake::new(response_tx)),
			path: file_name.to_string().unwrap(),
			offset
		})).unwrap();

		return match response_rx.blocking_recv().unwrap() {
			Ok(_) => Ok(()),
			Err(err) => if let VCError::VFSError(num) = err {
				Err(num as NTSTATUS)
			} else {
				Ok(())
			}
		}
	}

    fn set_allocation_size(
		&'h self,
		file_name: &widestring::U16CStr,
		alloc_size: i64,
		_info: &dokan::OperationInfo<'c, 'h, Self>,
		_context: &'c Self::Context,
	) -> dokan::OperationResult<()> {
		let (response_tx, response_rx) = oneshot::channel();

		self.tx.send(AppMessage::Filesystem(FilesystemMessage::SetAllocationSize {
			responder: Arc::new(AtomicTake::new(response_tx)),
			path: file_name.to_string().unwrap(),
			size: alloc_size
		})).unwrap();

		return match response_rx.blocking_recv().unwrap() {
			Ok(_) => Ok(()),
			Err(err) => if let VCError::VFSError(num) = err {
				Err(num as NTSTATUS)
			} else {
				Ok(())
			}
		}
	}

    fn get_disk_free_space(
		&'h self,
		_info: &dokan::OperationInfo<'c, 'h, Self>,
	) -> dokan::OperationResult<dokan::DiskSpaceInfo> {
		let binding = env::current_dir().unwrap();
		let current_dir = binding.as_path();
		
		Ok(dokan::DiskSpaceInfo {
			byte_count: fs2::total_space(&current_dir).unwrap(),
			free_byte_count: fs2::free_space(&current_dir).unwrap(),
			available_byte_count: fs2::available_space(&current_dir).unwrap() 
		})
	}

    fn get_volume_information(
		&'h self,
		_info: &dokan::OperationInfo<'c, 'h, Self>,
	) -> dokan::OperationResult<dokan::VolumeInfo> {
		Ok(VolumeInfo {
			name: U16CString::from_str("version control dbfs").unwrap(),
			serial_number: 0,
			max_component_length: 255,
			fs_flags: winnt::FILE_CASE_PRESERVED_NAMES
				| winnt::FILE_CASE_SENSITIVE_SEARCH
				| winnt::FILE_UNICODE_ON_DISK
				| winnt::FILE_PERSISTENT_ACLS
				| winnt::FILE_NAMED_STREAMS,
			fs_name: U16CString::from_str("NTFS").unwrap(),
		})
	}

    fn mounted(
		&'h self,
		_mount_point: &widestring::U16CStr,
		_info: &dokan::OperationInfo<'c, 'h, Self>,
	) -> dokan::OperationResult<()> {
		Ok(())
	}

    fn unmounted(
		&'h self,
		_info: &dokan::OperationInfo<'c, 'h, Self>
	)-> dokan::OperationResult<()> {
		Ok(())
	}

    fn get_file_security(
		&'h self,
		file_name: &widestring::U16CStr,
		security_information: u32,
		security_descriptor: winapi::um::winnt::PSECURITY_DESCRIPTOR,
		buffer_length: u32,
		_info: &dokan::OperationInfo<'c, 'h, Self>,
		_context: &'c Self::Context,
	) -> dokan::OperationResult<u32> {
		let (response_tx, response_rx) = oneshot::channel();

		self.tx.send(AppMessage::Filesystem(FilesystemMessage::GetFileSecurity {
			responder: Arc::new(AtomicTake::new(response_tx)),
			path: file_name.to_string().unwrap()
		})).unwrap();

		let file_security_descriptor = response_rx.blocking_recv().unwrap().unwrap();
		
		let len = file_security_descriptor.copy_to_buffer(security_information, security_descriptor, buffer_length);
		drop(file_security_descriptor);

		return match len {
			Ok(len) => Ok(len),
			Err(err) => if let VCError::VFSError(num) = err {
				Err(num as NTSTATUS)
			} else {
				Ok(0)
			}
		}
	}

    fn set_file_security(
		&'h self,
		file_name: &widestring::U16CStr,
		security_information: u32,
		security_descriptor: winnt::PSECURITY_DESCRIPTOR,
		_buffer_length: u32,
		_info: &dokan::OperationInfo<'c, 'h, Self>,
		_context: &'c Self::Context,
	) -> dokan::OperationResult<()> {
		let (response_tx, response_rx) = oneshot::channel();

		self.tx.send(AppMessage::Filesystem(FilesystemMessage::SetFileSecurity {
			responder: Arc::new(AtomicTake::new(response_tx)),
			path: file_name.to_string().unwrap(),
			security_information,
			security_descriptor: SecurityDescriptor::new_from_raw(security_descriptor),
		})).unwrap();

		return match response_rx.blocking_recv().unwrap() {
			Ok(_) => Ok(()),
			Err(err) => if let VCError::VFSError(num) = err {
				Err(num as NTSTATUS)
			} else {
				Ok(())
			}
		}
	}	
}
