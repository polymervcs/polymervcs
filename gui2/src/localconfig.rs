use common::{localconfig::localconfig::LocalConfig, pvcserror::PVCSError};
use dioxus::{logger::tracing::{self, trace}, signals::{Signal, Writable}};
use notify::{Config, Event, RecommendedWatcher, RecursiveMode, Watcher};
use tokio::sync::mpsc::channel;

#[derive(Clone, Copy)]
pub struct LocalConfigState {
    pub local_config: Signal<LocalConfig>
}

impl LocalConfigState {
    pub fn new(local_config: LocalConfig) -> LocalConfigState {
        LocalConfigState {
            local_config: Signal::new(local_config)
        }
    }
}

pub async fn watch(mut local_config_state: Signal<LocalConfig>) -> Result<(), PVCSError> {
    let (tx, mut rx) = channel::<()>(1);

    let mut watcher = RecommendedWatcher::new(
        move |ev: notify::Result<Event>| {
            if let Ok(ev) = ev {
                if ev.kind.is_modify() {
                    tx.blocking_send(()).unwrap();
                }
            }
        },
        Config::default(),
    )?;
    
    watcher.watch(&LocalConfig::path(), RecursiveMode::NonRecursive)?;

    while rx.recv().await.is_some() {
        tracing::info!("Local Config Modified, re-reading");
        let local_config = LocalConfig::read(&LocalConfig::path())?;
        local_config_state.set(local_config);
    } 

    Ok(())
}