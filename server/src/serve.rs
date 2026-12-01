use std::{net::{Ipv4Addr, SocketAddr}, path::PathBuf, sync::Arc};

use common::{auth::validation::serverurl::needs_tls, server_dir};
use dioxus::{prelude::*, server::axum::{Extension, Router, extract::Request, http::header::HOST, middleware::{self, Next}, response::{IntoResponse, Response}}};
use hotswap_config::prelude::HotswapConfig;
use tokio::{net::{TcpListener, UdpSocket}, sync::{mpsc, watch}};
use tokio_util::sync::CancellationToken;
use tower_http::compression::CompressionLayer;
use url::Url;

use crate::{auth::Auth, blobstorage::build_blob_storage, certs::{Tls, manage_cert, redirect_to_https, serve_https}, db::open_server_db, serverconfig::serverconfig::ServerConfig, serverstate::{ServerAuth, ServerBlobStorage}, uicomponents::app::App, updatecheck::spawn_update_check};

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

    let server_dir = server_dir();
    // The server db doesn't depend on the config, so it's opened once.
    let db = open_server_db(&server_dir).await.unwrap_or_else(|err| panic!("{err:#}"));

    let mut running = config.get();
    let mut shutdown = CancellationToken::new();
    let mut services = Services::new(&running, &server_dir, &db, &shutdown).await.unwrap_or_else(|err| panic!("{err:#}"));
    let (auth_tx, auth_rx) = watch::channel(services.auth.clone());
    spawn_update_check(auth_rx);

    loop {
        let next = tokio::select! {
            () = serve(services.clone(), &running) => return,
            next = next_services(&config, &running, &server_dir, &db, &mut changed_rx) => next,
        };
        // Dropping the old server's future above closed its listener and connections.
        shutdown.cancel();
        (running, services, shutdown) = next;
        auth_tx.send_replace(services.auth.clone());
        info!("Server config changed, restarted the server on port {}", running.listen_port());
    }
}

// Serves HTTPS with the managed certificate, with the HTTP port only redirecting to it, or HTTP without one.
async fn serve(services: Services, config: &ServerConfig) {
    // The server listens on all interfaces.
    let address = SocketAddr::new(Ipv4Addr::UNSPECIFIED.into(), config.listen_port());
    match services.tls.clone() {
        // dx's hot-patching only works over HTTP, through serve_router.
        Some(tls) => {
            info!("Serving HTTP/3 and HTTPS on port {}", address.port());
            let https = serve_https(address, tls, services.router());
            let redirect = async {
                if config.port == config.tls_port {
                    return std::future::pending().await;
                }
                info!("Redirecting HTTP on port {} to HTTPS", config.port);
                redirect_to_https(SocketAddr::new(Ipv4Addr::UNSPECIFIED.into(), config.port), config.public_url()).await
            };
            tokio::select! {
                result = https => result.unwrap_or_else(|err| panic!("Failed to serve HTTPS on {address}: {err}")),
                never = redirect => match never {},
            }
        },
        // Called again on every hot-patch, so it only builds the router.
        None => dioxus::server::serve_router(move || Box::pin(std::future::ready(Ok::<_, anyhow::Error>(services.router().layer(middleware::from_fn(ip_hosts_only))))) as _, address).await,
    }
}

// Waits for a changed config that starts cleanly. One that doesn't is logged, and the server keeps running as it is.
async fn next_services(config: &HotswapConfig<ServerConfig>, running: &ServerConfig, server_dir: &PathBuf, db: &toasty::Db, changed_rx: &mut mpsc::Receiver<()>) -> (Arc<ServerConfig>, Services, CancellationToken) {
    loop {
        let Some(()) = changed_rx.recv().await else {
            return std::future::pending().await;
        };
        let next = config.get();
        if *next == *running {
            continue;
        }
        if next.listen_port() != running.listen_port() {
            if let Err(err) = TcpListener::bind((Ipv4Addr::UNSPECIFIED, next.listen_port())).await {
                error!("Not restarting the server, port {} isn't available: {err}", next.listen_port());
                continue;
            }
        }
        // HTTP/3 needs the UDP port too, unless the running server already holds it.
        if next.tls_domain.is_some() && (running.tls_domain.is_none() || next.listen_port() != running.listen_port()) {
            if let Err(err) = UdpSocket::bind((Ipv4Addr::UNSPECIFIED, next.listen_port())).await {
                error!("Not restarting the server, UDP port {} for HTTP/3 isn't available: {err}", next.listen_port());
                continue;
            }
        }
        let shutdown = CancellationToken::new();
        match Services::new(&next, server_dir, db, &shutdown).await {
            Ok(services) => return (next, services, shutdown),
            Err(err) => {
                shutdown.cancel();
                error!("Not restarting the server with the changed config: {err:#}");
            }
        }
    }
}

// Without TLS, the server is only reached by IP address, since domain names are always served over TLS.
async fn ip_hosts_only(request: Request, next: Next) -> Response {
    let url = request.headers().get(HOST).and_then(|host| host.to_str().ok()).and_then(|host| Url::parse(&format!("http://{host}")).ok());
    if let Some(host) = url.as_ref().and_then(Url::host) && needs_tls(&host) {
        return (StatusCode::MISDIRECTED_REQUEST, "This server has no TLS, so it's only reached by IP address").into_response();
    }
    next.run(request).await
}

// What the routes share. Rebuilt on every restart, apart from the server db.
#[derive(Clone)]
struct Services {
    auth: ServerAuth,
    db: toasty::Db,
    blob_storage: ServerBlobStorage,
    server_dir: PathBuf,
    // With a certificate, HTTPS is served instead of HTTP.
    tls: Option<Tls>,
}

impl Services {
    // `shutdown` stops the background tasks these start.
    async fn new(config: &ServerConfig, server_dir: &PathBuf, db: &toasty::Db, shutdown: &CancellationToken) -> Result<Self, anyhow::Error> {
        let tls = match &config.tls_domain {
            Some(domain) => Some(manage_cert(server_dir, domain, config.tls_port, shutdown).await),
            None => None,
        };
        Ok(Self {
            auth: Auth::new(server_dir, &config.login_type, &config.smtp, &config.public_url(), shutdown).await?,
            db: db.clone(),
            blob_storage: build_blob_storage(server_dir, &config.s3).await?,
            server_dir: server_dir.clone(),
            tls,
        })
    }

    fn router(&self) -> Router {
        dioxus::server::router(App)
            .layer(Extension(self.auth.clone()))
            .layer(Extension(self.db.clone()))
            .layer(Extension(self.blob_storage.clone()))
            .layer(Extension(self.server_dir.clone()))
            .layer(CompressionLayer::new())
    }
}
