use common::localconfig::localconfig::LocalConfig;
use dioxus::prelude::*;
use hotswap_config::prelude::HotswapConfig;
use notify::{EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use tokio::sync::mpsc::channel;

pub fn use_local_config_provider() -> Result<Store<LocalConfig>, RenderError> {
    let hotswap_resource = use_resource(load_hotswap_config);
    let hotswap = hotswap_resource.suspend()?.cloned();

    let store = use_hook(|| Store::new(LocalConfig::clone(&hotswap.get())));

    let reloading_hotswap = hotswap.clone();
    use_future(move || reload_on_change(reloading_hotswap.clone()));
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

    // Not with hotswap's own file watch: `reload_on_change` watches instead
    match HotswapConfig::builder()
        .with_file(&config_path)
        .build::<LocalConfig>()
        .await
    {
        Ok(config) => config,
        Err(err) => {
            error!("Not reloading local config on external changes: {err}");
            HotswapConfig::new(initial_config)
        }
    }
}

/// Reloads the config when it changes on disk (`cmd` signing the GUI out, say). This watches the config's folder, not
/// the file: `LocalConfig::write` renames a new file over the config, and a watch on the file itself (as hotswap's is)
/// sees nothing after that.
#[expect(clippy::let_underscore_must_use, reason = "a full channel already has a reload pending")]
async fn reload_on_change(hotswap: HotswapConfig<LocalConfig>) {
    let (tx, mut rx) = channel(1);
    // A full channel already has a reload pending, which reads the config as it is then.
    let _watcher = match watch_config_folder(move || { let _ = tx.try_send(()); }) {
        Ok(watcher) => watcher,
        Err(err) => return error!("Not watching local config for external changes: {err:#}"),
    };

    while rx.recv().await.is_some() {
        if let Err(err) = hotswap.reload().await {
            warn!("Failed to reload local config: {err}");
        }
    }
}

/// Calls `on_change` whenever the config is written, from the watcher's thread
fn watch_config_folder(on_change: impl Fn() + Send + 'static) -> Result<RecommendedWatcher, anyhow::Error> {
    // Where `LocalConfig::write` writes it, past any links at the file (links in its folders stay in the path)
    let config_path = LocalConfig::resolved_path(&LocalConfig::path())?;
    let (Some(folder), Some(name)) = (config_path.parent(), config_path.file_name()) else {
        anyhow::bail!("Local config {} isn't a file in a folder", config_path.display());
    };
    let name = name.to_owned();

    let mut watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
        let Ok(event) = event else { return };
        // A rename over the config is a Modify(Name) with the config's path
        if matches!(event.kind, EventKind::Create(_) | EventKind::Modify(_))
            && event.paths.iter().any(|path| path.file_name() == Some(name.as_os_str()))
        {
            on_change();
        }
    })?;
    watcher.watch(folder, RecursiveMode::NonRecursive)?;
    Ok(watcher)
}

#[expect(clippy::let_underscore_must_use, reason = "a full channel already has a reload pending, and a closed one means the provider is shutting down")]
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
