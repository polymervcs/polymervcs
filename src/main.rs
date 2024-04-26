mod appmessage;
mod commands;
mod db;
mod httpserver;
mod operations;
mod systray;
mod dbfs;
mod vcerror;

use crate::appmessage::AppMessage;
use crate::vcerror::VCError;

use dbfs::windows::dbfshandler::DbFsHandler;
use dokan::{MountOptions, MountFlags, FileSystemMounter};
use tokio::sync::broadcast;
use tokio::try_join;
use widestring::U16CString;

#[tokio::main]
async fn main() {
    let (tx, rx) = broadcast::channel::<AppMessage>(16);
    drop(rx);

    let mount_point = U16CString::from_str("C:/dbfs/").unwrap();
    let mount_options = MountOptions {
		single_thread: false,
		flags: MountFlags::ALT_STREAM | MountFlags::DEBUG | MountFlags::STDERR,
		..Default::default()
	};

	let handler = DbFsHandler::new(tx.clone());

	dokan::init();
	
	let mut mounter = FileSystemMounter::new(&handler, &mount_point, &mount_options);
    let dbfs = mounter.mount().unwrap();    

    try_join!(
        tokio::spawn(db::database::init(tx.clone())),
        tokio::spawn(DbFsHandler::wait(tx.clone(), mount_point.clone())),
        // tokio::spawn(systray::init(tx.clone())),
        // tokio::spawn(httpserver::init(tx.clone()))
    ).unwrap();

    drop(dbfs);
    dokan::shutdown();
}
