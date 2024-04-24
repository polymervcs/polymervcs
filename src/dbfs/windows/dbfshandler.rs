use std::{env, path, sync::Arc};

use atomic_take::AtomicTake;
use bytes::{Bytes, BytesMut};
use dokan::{FileInfo, FileSystemHandler, VolumeInfo};
use tokio::sync::{broadcast::Sender, oneshot};
use widestring::{U16CString, UCString};

use winapi::{shared::ntstatus::*, um::winnt};

use crate::appmessage::AppMessage;

use super::{entry::Entry, entryhandler::EntryHandle};

#[derive(Debug)]
pub struct DbFsHandler {
	tx: Sender<AppMessage>
}

impl DbFsHandler {
	pub fn new(tx: Sender<AppMessage>) -> Self {				
		Self {
			tx: tx
		}
	}

	pub async fn wait<'a>(tx: Sender<AppMessage>, mount_point: UCString<u16>) -> Result<(), ()> {
		let mut rx = tx.subscribe();
		loop {
			let msg = rx.recv().await.unwrap();
			match msg {
				AppMessage::Quit => {
					let _ = dokan::unmount(mount_point);
					break;
				},
		
				_ => todo!(),
			}
		}
	
		Ok(())
	}
}

impl<'c, 'h: 'c> FileSystemHandler<'c, 'h> for DbFsHandler {
    type Context = EntryHandle;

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
		    Err(winapi::shared::ntstatus::STATUS_NOT_IMPLEMENTED)
	    }

    fn cleanup(
		    &'h self,
		    file_name: &widestring::U16CStr,
		    info: &dokan::OperationInfo<'c, 'h, Self>,
		    context: &'c Self::Context,
	    ) {
	    }

    fn close_file(
		    &'h self,
		    file_name: &widestring::U16CStr,
		    info: &dokan::OperationInfo<'c, 'h, Self>,
		    context: &'c Self::Context,
	    ) {
			let mut stat = context.entry.stat().write().unwrap();
			if let Some(mtime) = context.mtime_delayed.lock().unwrap().clone() {
				if mtime > stat.mtime {
					stat.mtime = mtime;
				}
			}
			if let Some(atime) = context.atime_delayed.lock().unwrap().clone() {
				if atime > stat.atime {
					stat.atime = atime;
				}
			}
	    }

    fn read_file(
		    &'h self,
		    file_name: &widestring::U16CStr,
		    offset: i64,
		    buffer: &mut [u8],
		    info: &dokan::OperationInfo<'c, 'h, Self>,
		    context: &'c Self::Context,
	    ) -> dokan::OperationResult<u32> {
			let offset = offset as usize;
			
			let (response_tx, response_rx) = oneshot::channel();
			self.tx.send(AppMessage::ReadFile {
				responder: Arc::new(AtomicTake::new(response_tx)),
				path: file_name.to_string().unwrap(),
				buffer_length: buffer.len(),
				offset: offset
			}).unwrap();

			let bytes = response_rx.blocking_recv().unwrap().unwrap();
			buffer[0..bytes.len()].copy_from_slice(&bytes[0..bytes.len()]);
			Ok(bytes.len() as u32)
	    }

    fn write_file(
		    &'h self,
		    file_name: &widestring::U16CStr,
		    offset: i64,
		    buffer: &[u8],
		    info: &dokan::OperationInfo<'c, 'h, Self>,
		    context: &'c Self::Context,
	    ) -> dokan::OperationResult<u32> {
		    let (response_tx, response_rx) = oneshot::channel();
			self.tx.send(AppMessage::WriteFile {
				responder: Arc::new(AtomicTake::new(response_tx)),
				path: file_name.to_string().unwrap(),
				buffer: Bytes::copy_from_slice(buffer),
				offset: offset as usize
			}).unwrap();

			let len = response_rx.blocking_recv().unwrap().unwrap();
			Ok(len as u32)
	    }

    fn flush_file_buffers(
		    &'h self,
		    file_name: &widestring::U16CStr,
		    info: &dokan::OperationInfo<'c, 'h, Self>,
		    context: &'c Self::Context,
	    ) -> dokan::OperationResult<()> {
		    Err(winapi::shared::ntstatus::STATUS_NOT_IMPLEMENTED)
	    }

    fn get_file_information(
		    &'h self,
		    file_name: &widestring::U16CStr,
		    _info: &dokan::OperationInfo<'c, 'h, Self>,
		    _context: &'c Self::Context,
	    ) -> dokan::OperationResult<FileInfo> {
			let (response_tx, response_rx) = oneshot::channel();

			self.tx.send(AppMessage::GetFileInfo {
				responder: Arc::new(AtomicTake::new(response_tx)),
				path: file_name.to_string().unwrap()
			}).unwrap();

			let file_info = response_rx.blocking_recv().unwrap().unwrap();
			Ok(file_info)
	    }

    fn find_files(
		    &'h self,
		    file_name: &widestring::U16CStr,
		    fill_find_data: impl FnMut(&dokan::FindData) -> dokan::FillDataResult,
		    info: &dokan::OperationInfo<'c, 'h, Self>,
		    context: &'c Self::Context,
	    ) -> dokan::OperationResult<()> {
		    Err(winapi::shared::ntstatus::STATUS_NOT_IMPLEMENTED)
	    }

    fn find_files_with_pattern(
		    &'h self,
		    file_name: &widestring::U16CStr,
		    pattern: &widestring::U16CStr,
		    fill_find_data: impl FnMut(&dokan::FindData) -> dokan::FillDataResult,
		    info: &dokan::OperationInfo<'c, 'h, Self>,
		    context: &'c Self::Context,
	    ) -> dokan::OperationResult<()> {
		    Err(winapi::shared::ntstatus::STATUS_NOT_IMPLEMENTED)
	    }

    fn set_file_attributes(
		    &'h self,
		    file_name: &widestring::U16CStr,
		    file_attributes: u32,
		    info: &dokan::OperationInfo<'c, 'h, Self>,
		    context: &'c Self::Context,
	    ) -> dokan::OperationResult<()> {
		    Err(winapi::shared::ntstatus::STATUS_NOT_IMPLEMENTED)
	    }

    fn set_file_time(
		    &'h self,
		    file_name: &widestring::U16CStr,
		    creation_time: dokan::FileTimeOperation,
		    last_access_time: dokan::FileTimeOperation,
		    last_write_time: dokan::FileTimeOperation,
		    info: &dokan::OperationInfo<'c, 'h, Self>,
		    context: &'c Self::Context,
	    ) -> dokan::OperationResult<()> {
			let (response_tx, response_rx) = oneshot::channel();

			self.tx.send(AppMessage::SetFileTime {
				responder: Arc::new(AtomicTake::new(response_tx)),
				path: file_name.to_string().unwrap()
			}).unwrap();

			response_rx.blocking_recv().unwrap().unwrap();

			Ok(())
	    }

    fn delete_file(
		    &'h self,
		    file_name: &widestring::U16CStr,
		    info: &dokan::OperationInfo<'c, 'h, Self>,
		    context: &'c Self::Context,
	    ) -> dokan::OperationResult<()> {
		    let (response_tx, response_rx) = oneshot::channel();

			self.tx.send(AppMessage::DeleteFile {
				responder: Arc::new(AtomicTake::new(response_tx)),
				path: file_name.to_string().unwrap()
			}).unwrap();

			response_rx.blocking_recv().unwrap().unwrap();

			Ok(())
	    }

    fn delete_directory(
		    &'h self,
		    file_name: &widestring::U16CStr,
		    info: &dokan::OperationInfo<'c, 'h, Self>,
		    context: &'c Self::Context,
	    ) -> dokan::OperationResult<()> {
		    Err(winapi::shared::ntstatus::STATUS_NOT_IMPLEMENTED)
	    }

    fn move_file(
		    &'h self,
		    file_name: &widestring::U16CStr,
		    new_file_name: &widestring::U16CStr,
		    replace_if_existing: bool,
		    info: &dokan::OperationInfo<'c, 'h, Self>,
		    context: &'c Self::Context,
	    ) -> dokan::OperationResult<()> {
		    Err(winapi::shared::ntstatus::STATUS_NOT_IMPLEMENTED)
	    }

    fn set_end_of_file(
		    &'h self,
		    file_name: &widestring::U16CStr,
		    offset: i64,
		    info: &dokan::OperationInfo<'c, 'h, Self>,
		    context: &'c Self::Context,
	    ) -> dokan::OperationResult<()> {
		    Err(winapi::shared::ntstatus::STATUS_NOT_IMPLEMENTED)
	    }

    fn set_allocation_size(
		    &'h self,
		    file_name: &widestring::U16CStr,
		    alloc_size: i64,
		    info: &dokan::OperationInfo<'c, 'h, Self>,
		    context: &'c Self::Context,
	    ) -> dokan::OperationResult<()> {
		    Err(winapi::shared::ntstatus::STATUS_NOT_IMPLEMENTED)
	    }

    fn get_disk_free_space(
		    &'h self,
		    info: &dokan::OperationInfo<'c, 'h, Self>,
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
		    mount_point: &widestring::U16CStr,
		    info: &dokan::OperationInfo<'c, 'h, Self>,
	    ) -> dokan::OperationResult<()> {
		    Ok(())
	    }

    fn unmounted(&'h self, info: &dokan::OperationInfo<'c, 'h, Self>) -> dokan::OperationResult<()> {
			Ok(())
	    }

    fn get_file_security(
		    &'h self,
		    file_name: &widestring::U16CStr,
		    security_information: u32,
		    security_descriptor: winapi::um::winnt::PSECURITY_DESCRIPTOR,
		    buffer_length: u32,
		    info: &dokan::OperationInfo<'c, 'h, Self>,
		    context: &'c Self::Context,
	    ) -> dokan::OperationResult<u32> {
		    Err(winapi::shared::ntstatus::STATUS_NOT_IMPLEMENTED)
	    }

    fn set_file_security(
		    &'h self,
		    file_name: &widestring::U16CStr,
		    security_information: u32,
		    security_descriptor: winapi::um::winnt::PSECURITY_DESCRIPTOR,
		    buffer_length: u32,
		    info: &dokan::OperationInfo<'c, 'h, Self>,
		    context: &'c Self::Context,
	    ) -> dokan::OperationResult<()> {
		    Err(winapi::shared::ntstatus::STATUS_NOT_IMPLEMENTED)
	    }

    fn find_streams(
		    &'h self,
		    file_name: &widestring::U16CStr,
		    fill_find_stream_data: impl FnMut(&dokan::FindStreamData) -> dokan::FillDataResult,
		    info: &dokan::OperationInfo<'c, 'h, Self>,
		    context: &'c Self::Context,
	    ) -> dokan::OperationResult<()> {
		    Err(winapi::shared::ntstatus::STATUS_NOT_IMPLEMENTED)
	    }
}