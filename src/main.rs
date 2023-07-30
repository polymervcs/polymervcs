mod appmessage;
mod commands;
mod db;
mod httpserver;
mod operations;
mod systray;
mod dbfs;

use crate::appmessage::AppMessage;

use tokio::sync::broadcast;
use tokio::try_join;

#[tokio::main]
async fn main() {
    let (tx, rx) = broadcast::channel::<AppMessage>(16);
    drop(rx);

    try_join!(
        tokio::spawn(db::database::init(tx.clone())),
        // tokio::spawn(dbfs::windows::dbfs::init(tx.clone())),
        // tokio::spawn(systray::init(tx.clone())),
        // tokio::spawn(httpserver::init(tx.clone()))
    ).unwrap();
}
