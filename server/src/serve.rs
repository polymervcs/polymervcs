use std::{net::{Ipv4Addr, SocketAddr}, path::PathBuf, sync::Arc};

use common::current_dir;
use dioxus::{prelude::*, server::axum::{Extension, Router}};
use hotswap_config::prelude::HotswapConfig;
use tokio::{net::TcpListener, sync::{mpsc, watch}};
use tokio_util::sync::CancellationToken;
use tower_http::compression::CompressionLayer;

use crate::{auth::Auth, blobstorage::build_blob_storage, db::open_server_db, serverconfig::serverconfig::ServerConfig, serverstate::{ServerAuth, ServerBlobStorage}, uicomponents::app::App, updatecheck::spawn_update_check};

pub(crate) fn launch() {
    let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build().expect("Failed to start the async runtime");
    runtime.block_on(run());
}

// Serves until the config file changes, then restarts the server in-process with the new config.
async fn run() {
    let config = ServerConfig::load().await.unwrap_or_else(|err| panic!("{err:#}"));
    let (changed_tx, mut changed_rx) = mpsc::channel(1);
    // A full channel already has a change waiting.
    let _subscription = config.subscribe(move || { let _ = changed_tx.try_send(()); }).await;

    let current_dir = current_dir().unwrap_or_else(|err| panic!("{err:#}"));
    // The server db doesn't depend on the config, so it's opened once.
    let db = open_server_db(&current_dir).await.unwrap_or_else(|err| panic!("{err:#}"));

    let mut running = config.get();
    let mut shutdown = CancellationToken::new();
    let mut services = Services::new(&running, &current_dir, &db, &shutdown).await.unwrap_or_else(|err| panic!("{err:#}"));
    let (auth_tx, auth_rx) = watch::channel(services.auth.clone());
    spawn_update_check(auth_rx);

    loop {
        let next = tokio::select! {
            () = serve(services.clone(), running.port) => return,
            next = next_services(&config, &running, &current_dir, &db, &mut changed_rx) => next,
        };
        // Dropping the old server's future above closed its listener and connections.
        shutdown.cancel();
        (running, services, shutdown) = next;
        auth_tx.send_replace(services.auth.clone());
        info!("Server config changed, restarted the server on port {}", running.port);
    }
}

async fn serve(services: Services, port: u16) {
    // The server listens on all interfaces.
    let address = SocketAddr::new(Ipv4Addr::UNSPECIFIED.into(), port);
    // Called again on every hot-patch, so it only builds the router.
    dioxus::server::serve_router(move || Box::pin(std::future::ready(Ok::<_, anyhow::Error>(services.router()))) as _, address).await;
}

// Waits for a changed config that starts cleanly. One that doesn't is logged, and the server keeps running as it is.
async fn next_services(config: &HotswapConfig<ServerConfig>, running: &ServerConfig, current_dir: &PathBuf, db: &toasty::Db, changed_rx: &mut mpsc::Receiver<()>) -> (Arc<ServerConfig>, Services, CancellationToken) {
    loop {
        let Some(()) = changed_rx.recv().await else {
            return std::future::pending().await;
        };
        let next = config.get();
        if *next == *running {
            continue;
        }
        if next.port != running.port {
            if let Err(err) = TcpListener::bind((Ipv4Addr::UNSPECIFIED, next.port)).await {
                error!("Not restarting the server, port {} isn't available: {err}", next.port);
                continue;
            }
        }
        let shutdown = CancellationToken::new();
        match Services::new(&next, current_dir, db, &shutdown).await {
            Ok(services) => return (next, services, shutdown),
            Err(err) => {
                shutdown.cancel();
                error!("Not restarting the server with the changed config: {err:#}");
            }
        }
    }
}

// What the routes share. Rebuilt on every restart, apart from the server db.
#[derive(Clone)]
struct Services {
    auth: ServerAuth,
    db: toasty::Db,
    blob_storage: ServerBlobStorage,
    current_dir: PathBuf,
}

impl Services {
    // `shutdown` stops the background tasks these start.
    async fn new(config: &ServerConfig, current_dir: &PathBuf, db: &toasty::Db, shutdown: &CancellationToken) -> Result<Self, anyhow::Error> {
        Ok(Self {
            auth: Auth::new(current_dir, &config.login_type, &config.smtp, &config.public_url(), shutdown).await?,
            db: db.clone(),
            blob_storage: build_blob_storage(current_dir, &config.s3).await?,
            current_dir: current_dir.clone(),
        })
    }

    fn router(&self) -> Router {
        dioxus::server::router(App)
            .layer(Extension(self.auth.clone()))
            .layer(Extension(self.db.clone()))
            .layer(Extension(self.blob_storage.clone()))
            .layer(Extension(self.current_dir.clone()))
            .layer(CompressionLayer::new())
    }
}
