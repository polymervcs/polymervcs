mod appmessage;
mod database;
mod commands;
mod systray;

mod dbfs;
mod ipc;

use std::fs;

use appmessage::AppMessage;
use common::vcerror::VCError;
use dbfs::dbfshandler::DbFsHandler;
use dokan::{FileSystemMounter, MountFlags, MountOptions};
use tokio::sync::broadcast::{self, Sender};
use tokio::runtime;
use widestring::U16CString;

fn main(){

    let mount_point = "C:\\dbfs";

    let rt = runtime::Runtime::new().unwrap();

    let (tx, _rx) = broadcast::channel::<AppMessage>(16);

    rt.spawn(start_db(tx.clone()));
    rt.spawn(ipc::init(rt.handle().clone(), tx.clone()));
    rt.spawn(systray::init(tx.clone()));
    rt.spawn(unmount(tx.clone(), &mount_point));

    init_dokan_and_block(tx.clone(), mount_point);
}

pub fn init_dokan_and_block(tx: Sender<AppMessage>, mount_point: &str) {    
    let _ = fs::remove_dir_all(mount_point);
    let _ = fs::create_dir(mount_point);
    let mount_point = U16CString::from_str(mount_point).unwrap();
    let mount_options = MountOptions {
        single_thread: false,
        flags: MountFlags::DEBUG | MountFlags::STDERR | MountFlags::MOUNT_MANAGER,
        ..Default::default()
    };

    let handler = DbFsHandler::new(tx.clone()).unwrap();

    dokan::init();
    
    let mut mounter = FileSystemMounter::new(&handler, &mount_point, &mount_options);
    let dbfs = match mounter.mount() {
        Ok(dbfs) => dbfs,
        Err(err) => {
            print!("{}", err);
            return 
        },
    };

    drop(dbfs);
    
    // blocks here until dokan::unmount() is called

    dokan::shutdown();
}

async fn unmount(tx: Sender<AppMessage>, mount_point: &str) {
    let mount_point = U16CString::from_str(mount_point).unwrap();
    let mut rx = tx.subscribe();
    while let Ok(msg) = rx.recv().await {
        match msg {
            AppMessage::Quit => {
                if dokan::unmount(&mount_point) {
                    println!("File system will unmount...")
                } else {
                    eprintln!("Failed to unmount file system.");
                }
                break;
            },
            _ => (),
        }
    }
}

async fn start_db(tx: Sender<AppMessage>,) {
    match database::init(tx).await {
        Ok(_) => (),
        Err(err) => match err {
            VCError::CommitError(err) => {
                eprint!("{}", err);
            },
            VCError::DatabaseError(err) => {
                eprint!("{}", err);
            },
            VCError::VFSError(err) => {
                eprint!("{}", err);
            },
        }
    };
}
