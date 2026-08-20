use std::ops::{Deref, DerefMut};

use common::{localconfig::localconfig::LocalConfig, pvcserror::PVCSError};
use dioxus::prelude::*;
use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use tokio::sync::mpsc::channel;

#[derive(Clone, Copy)]
pub struct LocalConfigSignal(Signal<LocalConfig>);

impl LocalConfigSignal {
    pub fn use_context_provider() -> Result<Self, RenderError> {
        let local_config_resource = use_resource(move || async move {
            LocalConfig::read(&LocalConfig::path()).unwrap()
        });
        let local_config = local_config_resource.suspend()?.cloned();
        
        let mut local_config_signal = Self(use_signal(|| local_config));
        use_future(move || async move {
            let _ = local_config_signal.watch().await;
        });

        Ok(use_context_provider(|| local_config_signal))
    }

    pub fn read(&self) -> ReadableRef<'_, Signal<LocalConfig>> {
        self.0.read()
    }

    pub fn cloned(&self) -> LocalConfig {
        self.0.cloned()
    }

    pub fn write(&mut self) -> LocalConfigWriteGuard<'_> {
        LocalConfigWriteGuard(self.0.write())
    }

    pub async fn watch(&mut self) -> Result<(), PVCSError> {
        let (tx, mut rx) = channel(1);

        let mut watcher = RecommendedWatcher::new(
            move |ev: notify::Result<Event>| {
                let Ok(ev) = ev else { return; };
                let EventKind::Modify(_modify) = ev.kind else { return; };
                tx.blocking_send(()).unwrap();
            },
            notify::Config::default(),
        )?;

        watcher.watch(&LocalConfig::path(), RecursiveMode::NonRecursive)?;

        while rx.recv().await.is_some() {
            let Ok(new_config) = LocalConfig::read(&LocalConfig::path()) else { continue; };
            if *self.read() != new_config {
                *self.write() = new_config;
            }
        }

        Ok(())
    }
}

pub fn use_local_config() -> LocalConfigSignal {
    use_context::<LocalConfigSignal>()
}

pub struct LocalConfigWriteGuard<'a>(WritableRef<'a, Signal<LocalConfig>>);

impl Deref for LocalConfigWriteGuard<'_> {
    type Target = LocalConfig;
    fn deref(&self) -> &LocalConfig {
        &self.0
    }
}

impl DerefMut for LocalConfigWriteGuard<'_> {
    fn deref_mut(&mut self) -> &mut LocalConfig {
        &mut self.0
    }
}

impl Drop for LocalConfigWriteGuard<'_> {
    fn drop(&mut self) {
        let _ = self.0.write(&LocalConfig::path());
    }
}
