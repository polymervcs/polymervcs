use dokan::{
	FileSystemMounter,
	MountFlags, MountOptions
};

use tokio::sync::{broadcast::Sender, RwLock};
use widestring::U16CString;

use crate::appmessage::AppMessage;

use super::dbfshandler::DbFsHandler;

pub async fn init(tx: Sender<AppMessage>) {
	let mount_point = U16CString::from_str("C:/dbfs/").unwrap();

	let options = MountOptions {
		single_thread: true,
		flags: MountFlags::ALT_STREAM | MountFlags::DEBUG | MountFlags::STDERR,
		..Default::default()
	};

	let handler = DbFsHandler::new(tx.clone());

	dokan::init();
	let mut mounter = FileSystemMounter::new(&handler, &mount_point, &options);
	let file_system = RwLock::new(mounter.mount().unwrap());

	let mut rx = tx.subscribe();
    loop {
        let msg = rx.recv().await.unwrap();
        match msg {
            AppMessage::Quit => break,
            _ => todo!(),
        }
    }

	dokan::unmount(&mount_point);
	drop(file_system);
	dokan::shutdown();

}