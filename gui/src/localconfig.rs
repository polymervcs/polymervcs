use common::localconfig::localconfig::LocalConfig;
use dioxus::prelude::*;
use hotswap_config::prelude::HotswapConfig;
use tokio::sync::mpsc::channel;

pub fn use_local_config_provider() -> Result<Store<LocalConfig>, RenderError> {
    let hotswap_resource = use_resource(load_hotswap_config);
    let hotswap = hotswap_resource.suspend()?.cloned();

    let store = use_hook(|| Store::new(LocalConfig::clone(&hotswap.get())));

    use_future(move || apply_reloads(hotswap.clone(), store));

    // Every write to any part of the store (through any nested field) marks this
    // deep read as dirty, so this persists the whole config on any change.
    use_effect(move || {
        let snapshot = store.cloned();
        if let Err(err) = snapshot.write(&LocalConfig::path()) {
            error!("Failed to save local config: {err:#}");
        }
    });

    Ok(use_context_provider(|| store))
}

pub fn use_local_config() -> Store<LocalConfig> {
    use_context::<Store<LocalConfig>>()
}

async fn load_hotswap_config() -> HotswapConfig<LocalConfig> {
    let config_path = LocalConfig::path();

    let initial_config = LocalConfig::read_or_recover(&config_path);
    if let Err(err) = initial_config.write(&config_path) {
        error!("Failed to save local config: {err:#}");
    }

    match HotswapConfig::builder()
        .with_file(&config_path)
        .with_file_watch(true)
        .build::<LocalConfig>()
        .await
    {
        Ok(config) => config,
        Err(err) => {
            error!("Not watching local config for external changes: {err}");
            HotswapConfig::new(initial_config)
        }
    }
}

async fn apply_reloads(hotswap: HotswapConfig<LocalConfig>, mut store: Store<LocalConfig>) {
    let (tx, mut rx) = channel(1);
    // A full channel already has a reload pending, and a closed one means the
    // provider is shutting down; neither needs another notification.
    let _subscription = hotswap.subscribe(move || { let _ = tx.try_send(()); }).await;

    while rx.recv().await.is_some() {
        let new_config = hotswap.get();
        if *store.peek() != *new_config {
            store.set(LocalConfig::clone(&new_config));
        }
    }
}


    Ok(())
}
