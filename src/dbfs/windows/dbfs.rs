use dokan::{
	FileSystemMounter,
	map_win32_error_to_ntstatus,
	MountOptions,
	MountFlags,
	FileSystemHandler,
	OperationResult, 
	win32_ensure, CreateFileInfo, FillDataError, IO_SECURITY_CONTEXT, OperationInfo, FileInfo, FindData, FillDataResult, FileTimeOperation, DiskSpaceInfo, VolumeInfo, FindStreamData
};

use dokan_sys::{
	win32::{
		FILE_CREATE, FILE_DELETE_ON_CLOSE, FILE_DIRECTORY_FILE, FILE_MAXIMUM_DISPOSITION,
		FILE_NON_DIRECTORY_FILE, FILE_OPEN, FILE_OPEN_IF, FILE_OVERWRITE, FILE_OVERWRITE_IF,
		FILE_SUPERSEDE,
	}
};
use std::{
	borrow::Borrow,
	collections::HashMap,
	hash::{Hash, Hasher},
	mem,
	pin::Pin,
	ptr,
	os::windows::io::AsRawHandle,
	sync::{
		Arc,
		atomic::{AtomicBool, AtomicU64, Ordering}, Weak
	},
	time::SystemTime,
};
use tokio::sync::{broadcast::{Sender}, RwLock, Mutex};
use winapi::{
	shared::{minwindef, ntdef, ntstatus::*, winerror},
	um::{errhandlingapi::GetLastError, heapapi, securitybaseapi, winnt},
};
use widestring::{U16CString, U16CStr, U16Str, U16String};

use crate::appmessage::AppMessage;

#[derive(Debug)]
struct DbFsHandler {
	tx: Sender<AppMessage>,
}

impl DbFsHandler {
	fn new(tx: Sender<AppMessage>) -> Self {
		Self {
			tx: tx
		}
	}
}

pub async fn init(tx: Sender<AppMessage>) {
	// let mount_point = U16CString::from_str("C:/dbfs/").unwrap();

	// let options = MountOptions {
	// 	single_thread: true,
	// 	flags: MountFlags::ALT_STREAM | MountFlags::DEBUG | MountFlags::STDERR,
	// 	..Default::default()
	// };

	// let handler = DbFsHandler::new(tx.clone());

	// dokan::init();
	// let mut mounter = FileSystemMounter::new(&handler, &mount_point, &options);
	// let file_system = RwLock::new(mounter.mount().unwrap());

	// let mut rx = tx.subscribe();
    // loop {
    //     let msg = rx.recv().await.unwrap();
    //     match msg {
    //         AppMessage::Quit => break,
    //         _ => todo!(),
    //     }
    // }

	// dokan::unmount(&mount_point);
	// drop(file_system);
	// dokan::shutdown();
}