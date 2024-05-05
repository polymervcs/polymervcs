mod appmessage;
mod commands;
mod db;
mod httpserver;
mod operations;
mod systray;
mod dbfs;
mod vcerror;

use crate::appmessage::AppMessage;

use dbfs::windows::dbfshandler::DbFsHandler;
use tokio::sync::broadcast;
use tokio::task::JoinError;
use tokio::try_join;

#[tokio::main]
async fn main() -> Result<(), JoinError>{

    let mount_point = "C:\\dbfs";

    let (tx, _rx) = broadcast::channel::<AppMessage>(16);

    let res = try_join!(
        tokio::spawn(db::database::init(tx.clone())),
        tokio::spawn(DbFsHandler::unmount(tx.clone(), mount_point)),
        tokio::task::spawn_blocking(move || { DbFsHandler::init(tx.clone(), mount_point) }),
        
        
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
