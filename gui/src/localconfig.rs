use common::localconfig::localconfig::LocalConfig;
use dioxus::prelude::*;
use notify::{Event, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use tokio::sync::mpsc::channel;

pub fn use_local_config_provider() -> Result<Store<LocalConfig>, RenderError> {
    let local_config_resource = use_resource(move || async move {
        LocalConfig::read(&LocalConfig::path()).unwrap()
    });
    let initial_config = local_config_resource.suspend()?.cloned();

    let store = use_hook(|| Store::new(initial_config));

    use_future(move || async move {
        let _ = watch_external_changes(store).await;
    });

    // Every write to any part of the store (through any nested field) marks this
    // deep read as dirty, so this persists the whole config on any change.
    use_effect(move || {
        let snapshot = store.cloned();
        let _ = snapshot.write(&LocalConfig::path());
    });

    Ok(use_context_provider(|| store))
}

pub fn use_local_config() -> Store<LocalConfig> {
    use_context::<Store<LocalConfig>>()
}

async fn watch_external_changes(mut store: Store<LocalConfig>) -> Result<(), anyhow::Error> {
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
        if store.cloned() != new_config {
            store.set(new_config);
        }
    }

    Ok(())
}
