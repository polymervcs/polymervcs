use std::{fs, path::PathBuf};

use notify::{Event, RecommendedWatcher, RecursiveMode, Watcher};
use tokio::sync::mpsc::{self, Receiver};

use crate::{config::Config, error::Error};

pub fn watch(config_path: &PathBuf) -> Result<Receiver<Result<Event, notify::Error>>, Error> {    
    let (tx, rx) = mpsc::channel(16);
    let mut watcher = RecommendedWatcher::new(
        move |res| { let _ = tx.try_send(res); },
        notify::Config::default(),
    )?;
    watcher.watch(&config_path, RecursiveMode::NonRecursive).unwrap();

    Ok(rx)
}

pub fn read(config_path: &PathBuf) -> Result<Config, Error> {
    let config_str = fs::read_to_string(config_path)?;
    Ok(toml::from_str::<Config>(&config_str)?)
}

pub fn write(config_path: &PathBuf, config: &Config) -> Result<(), Error> {
    let config_str = toml::to_string_pretty(config).unwrap();
    Ok(fs::write(config_path, config_str)?)
}