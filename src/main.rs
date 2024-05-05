mod appmessage;
mod commands;
mod db;
mod httpserver;
mod operations;
mod systray;
mod dbfs;
mod vcerror;

use std::fs;

use crate::appmessage::AppMessage;

use dbfs::windows::dbfshandler::DbFsHandler;
use dokan::{MountOptions, MountFlags, FileSystemMounter};
use tokio::sync::broadcast;
use tokio::task::JoinError;
use tokio::try_join;
use widestring::U16CString;

#[tokio::main]
async fn main() -> Result<(), JoinError>{
    let (tx, _rx) = broadcast::channel::<AppMessage>(16);

    let res = try_join!(
        tokio::spawn(db::database::init(tx.clone())),
        tokio::task::spawn_blocking(move || { 
            let mount_point = "C:/dbfs/";
            fs::remove_dir_all(&mount_point);
            fs::create_dir(&mount_point);
            let mount_point = U16CString::from_str(mount_point).unwrap();
            let mount_options = MountOptions {
                single_thread: false,
                flags: MountFlags::DEBUG | MountFlags::STDERR,
                ..Default::default()
            };
        
            let handler = DbFsHandler::new(tx.clone()).unwrap();
        
            dokan::init();
            
            let mut mounter = FileSystemMounter::new(&handler, &mount_point, &mount_options);
            let dbfs = mounter.mount().unwrap();    
        
            let mut rx = tx.subscribe();
            loop {
                match rx.blocking_recv().unwrap() {
                    AppMessage::Quit => {
                        break;
                    },
                    _ => continue,
                }
            }

            dokan::unmount(&mount_point);
            drop(dbfs);
            dokan::shutdown();
        }),
        // tokio::spawn(systray::init(tx.clone())),
        // tokio::spawn(httpserver::init(tx.clone()))
    );

    return match res {
        Ok(_) => Ok(()),
        Err(err) => {
            println!("{}", err);
            Err(err)
        },
    }
}
