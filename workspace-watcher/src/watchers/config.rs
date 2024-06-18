use std::path::PathBuf;

use notify::{Event, RecommendedWatcher, RecursiveMode, Watcher};
use tokio::sync::mpsc::{self, Receiver};

use crate::error::Error;

pub fn watch(config_path: &PathBuf) -> Result<Receiver<Result<Event, notify::Error>>, Error> {    
    let (tx, rx) = mpsc::channel(16);
    let mut watcher = RecommendedWatcher::new(
        move |res| { let _ = tx.try_send(res); },
        notify::Config::default(),
    )?;
    watcher.watch(config_path.as_path(), RecursiveMode::NonRecursive).unwrap();

    Ok(rx)
}
