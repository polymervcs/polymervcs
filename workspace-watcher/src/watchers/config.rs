use std::path::PathBuf;

use common::{localconfig::localconfig, vcerror::VCError};
use notify::{Event, RecommendedWatcher, RecursiveMode, Watcher};
use tokio::sync::mpsc::{self, Receiver};

pub fn watch(config_path: &PathBuf) -> Result<Receiver<Result<Event, notify::Error>>, VCError> {    
    let (tx, rx) = mpsc::channel(16);
    let mut watcher = RecommendedWatcher::new(
        move |res| { let _ = tx.try_send(res); },
        notify::Config::default(),
    )?;

    localconfig::ensure_exists(config_path)?;

    watcher.watch(&config_path, RecursiveMode::NonRecursive).unwrap();

    Ok(rx)
}
