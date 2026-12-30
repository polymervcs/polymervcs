use std::{net::{Ipv4Addr, SocketAddr}, path::{Path, PathBuf}, sync::Arc};

use common::{auth::validation::serverurl::needs_tls, paths::server_dir};
use dioxus::{prelude::*, server::axum::{Extension, Router, extract::Request, http::header::HOST, middleware::{self, Next}, response::{IntoResponse, Response}}};
use tower_http::compression::CompressionLayer;
use url::Url;

use crate::{auth::Auth, blobstorage::build_blob_storage, certs::{Tls, manage_cert, redirect_to_https, serve_https}, db::open_server_db, events::events::Events, serverconfig::serverconfig::ServerConfig, serverstate::{ServerAuth, ServerBlobStorage, ServerWebhookSender}, uicomponents::app::App, updatecheck::spawn_update_check, webhooks::{webhookdispatcher::spawn_webhook_dispatcher, webhooksender::WebhookSender}};

pub(crate) fn launch() {
    #[expect(clippy::expect_used, reason = "the server can't run without its async runtime")]
    let runtime = tokio::runtime::Builder::new_multi_thread().enable_all().build().expect("Failed to start the async runtime");
    runtime.block_on(run());
}

async fn run() {
    let config = ServerConfig::load().unwrap_or_else(|err| panic!("{err:#}"));
    let server_dir = server_dir();
    let db = open_server_db(&server_dir).await.unwrap_or_else(|err| panic!("{err:#}"));
    let services = Services::new(&config, &server_dir, &db).await.unwrap_or_else(|err| panic!("{err:#}"));
    spawn_update_check(services.auth.clone());
    serve(services, &config).await;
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

// Without TLS, the server is only reached by IP address, since domain names are always served over TLS.
pub(crate) async fn ip_hosts_only(request: Request, next: Next) -> Response {
    let url = request.headers().get(HOST).and_then(|host| host.to_str().ok()).and_then(|host| Url::parse(&format!("http://{host}")).ok());
    if let Some(host) = url.as_ref().and_then(Url::host) && needs_tls(&host) {
        return (StatusCode::MISDIRECTED_REQUEST, "This server has no TLS, so it's only reached by IP address").into_response();
    }
    next.run(request).await
}

// What the routes share.
#[derive(Clone)]
pub(crate) struct Services {
    pub(crate) auth: ServerAuth,
    db: toasty::Db,
    blob_storage: ServerBlobStorage,
    server_dir: PathBuf,
    pub(crate) events: Events,
    webhook_sender: ServerWebhookSender,
    // With a certificate, HTTPS is served instead of HTTP.
    tls: Option<Tls>,
}

impl Services {
    pub(crate) async fn new(config: &ServerConfig, server_dir: &Path, db: &toasty::Db) -> Result<Self, anyhow::Error> {
        let tls = match &config.tls_domain {
            Some(domain) => Some(manage_cert(server_dir, domain, config.tls_port, config.tls_type, config.cert_warden.as_ref()).await?),
            None => None,
        };
        let events = Events::new();
        let auth = Auth::new(server_dir, &config.login_type, &config.smtp, &config.public_url(), config.webhook_private_addresses, &events).await?;
        // It fails if the system has no CA certificates, which a server without webhooks can do without
        let webhook_sender = match WebhookSender::new(config.webhook_private_addresses) {
            Ok(sender) => Some(Arc::new(sender)),
            Err(err) => {
                error!("Events won't be sent to webhooks, as the HTTP client for it can't be built: {:#}", anyhow::Error::from(err));
                None
            },
        };
        if let Some(sender) = &webhook_sender {
            spawn_webhook_dispatcher(auth.clone(), &events, sender.clone());
        }
        Ok(Self {
            auth,
            db: db.clone(),
            blob_storage: build_blob_storage(server_dir, &config.s3).await?,
            server_dir: server_dir.to_path_buf(),
            events,
            webhook_sender,
            tls,
        })
    }

    pub(crate) fn router(&self) -> Router {
        dioxus::server::router(App)
            .layer(Extension(self.auth.clone()))
            .layer(Extension(self.db.clone()))
            .layer(Extension(self.blob_storage.clone()))
            .layer(Extension(self.server_dir.clone()))
            .layer(Extension(self.events.clone()))
            .layer(Extension(self.webhook_sender.clone()))
            .layer(CompressionLayer::new())
    }
}
