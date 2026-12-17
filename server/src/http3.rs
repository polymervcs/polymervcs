use std::{io, net::SocketAddr, sync::Arc, time::Duration};

use axum::{Router, http::{HeaderValue, header::ALT_SVC}};
use dioxus::logger::tracing::debug;
use quinn::{Endpoint, Incoming, ServerConfig, crypto::rustls::QuicServerConfig};
use rustls_acme::rustls;
use tokio::{sync::watch, task::JoinSet, time::{Instant, sleep}};
use tower_http::set_header::SetResponseHeaderLayer;

const ALPN: &[u8] = b"h3";
// The public URL has no port, and TLS-ALPN-01 only reaches 443, so clients find HTTP/3 there too.
const ALT_SVC_VALUE: &str = "h3=\":443\"; ma=86400";
const REBIND_TIMEOUT: Duration = Duration::from_secs(5);
const REBIND_INTERVAL: Duration = Duration::from_millis(100);

// Takes the TLS config's certificate resolver, but offers only HTTP/3.
pub(crate) fn quic_config(mut tls: rustls::ServerConfig) -> ServerConfig {
    tls.alpn_protocols = vec![ALPN.to_vec()];
    #[expect(clippy::expect_used, reason = "it only fails without TLS 1.3's AES-128-GCM, which aws-lc-rs' provider always has")]
    let crypto = QuicServerConfig::try_from(tls).expect("The TLS config can't be used for QUIC");
    ServerConfig::with_crypto(Arc::new(crypto))
}

// Binds the UDP port for HTTP/3. A restart's old endpoint holds the port until its connections finish closing.
pub(crate) async fn bind(address: SocketAddr, config: ServerConfig) -> io::Result<Endpoint> {
    let deadline = Instant::now() + REBIND_TIMEOUT;
    loop {
        match Endpoint::server(config.clone(), address) {
            Err(err) if err.kind() == io::ErrorKind::AddrInUse && Instant::now() < deadline => sleep(REBIND_INTERVAL).await,
            result => return result,
        }
    }
}

// Tells clients of the TCP server that HTTP/3 is served too.
pub(crate) fn advertise(router: Router) -> Router {
    router.layer(SetResponseHeaderLayer::if_not_present(ALT_SVC, HeaderValue::from_static(ALT_SVC_VALUE)))
}

// Serves `router` over HTTP/3 until dropped, taking each new certificate from `configs`.
pub(crate) async fn serve(endpoint: Endpoint, mut configs: watch::Receiver<ServerConfig>, router: Router) {
    let _close = CloseOnDrop(endpoint.clone());
    // Dropped with this future, which ends the connections.
    let mut connections = JoinSet::new();
    loop {
        tokio::select! {
            Ok(()) = configs.changed() => endpoint.set_server_config(Some(configs.borrow_and_update().clone())),
            Some(incoming) = endpoint.accept() => { connections.spawn(serve_connection(incoming, router.clone())); },
            Some(_) = connections.join_next(), if !connections.is_empty() => {},
        }
    }
}

async fn serve_connection(incoming: Incoming, router: Router) {
    let connection = match incoming.await {
        Ok(connection) => connection,
        Err(err) => return debug!("HTTP/3 handshake failed: {err}"),
    };
    let remote = connection.remote_address();
    let connection = match h3::server::Connection::new(h3_quinn::Connection::new(connection)).await {
        Ok(connection) => connection,
        Err(err) => return debug!("HTTP/3 connection from {remote} failed to start: {err}"),
    };
    if let Err(err) = h3_axum::serve_h3_connection_with_axum(router, connection).await {
        debug!("HTTP/3 connection from {remote} ended: {err}");
    }
}

// Closes the endpoint's connections right away, so a restart can bind the port again.
struct CloseOnDrop(Endpoint);

impl Drop for CloseOnDrop {
    fn drop(&mut self) {
        self.0.close(0u32.into(), b"");
    }
}
