use std::{io, net::{Ipv4Addr, SocketAddr}, path::{Path, PathBuf}, sync::Arc, time::{Duration, SystemTime}};

use axum::Router;
use axum_server::tls_rustls::{RustlsAcceptor, RustlsConfig};
use dioxus::logger::tracing::{debug, error, info};
use futures_util::StreamExt;
use rustls_acme::{AcmeConfig, AcmeState, Event, EventOk, UseChallenge, acme::ACME_TLS_ALPN_NAME, caches::DirCache, rustls::ServerConfig};
use tokio::{net::TcpListener, sync::Notify, time::{Instant, interval_at}};
use tokio_util::sync::CancellationToken;

const CERT_DIR: &str = "cert";
const LETS_ENCRYPT_ENV: &str = "LETS_ENCRYPT_PRODUCTION";
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);
const SLEEP_CHECK: Duration = Duration::from_secs(60 * 60);
const SLEEP_TOLERANCE: Duration = Duration::from_secs(60);
const CERT_LOAD_TIMEOUT: Duration = Duration::from_secs(10);

// Serves the certificate that rustls-acme keeps, and answers its TLS-ALPN-01 challenges.
#[derive(Clone)]
pub(crate) struct Tls {
    config: RustlsConfig,
    // Notified once the TLS port is bound, so no challenge is triggered before something can answer it.
    bound: Arc<Notify>,
}

// Gets the certificate for `domain` from Let's Encrypt once `serve_https` listens on the TLS port, and keeps it renewed
// until `shutdown`. With the staging server, it only reports whether getting a certificate on `tls_port` worked, then exits.
pub(crate) async fn manage_cert(server_dir: &Path, domain: &str, tls_port: u16, shutdown: &CancellationToken) -> Tls {
    let production = std::env::var_os(LETS_ENCRYPT_ENV).is_some();
    let cache_dir = server_dir.join(CERT_DIR);
    let state = acme_state(domain, &cache_dir, production);
    if !production {
        test_staging(state, domain, tls_port).await
    }
    let tls = Tls::new(&state);
    tokio::spawn(keep_cert(state, domain.to_owned(), cache_dir, tls.clone(), shutdown.clone()));
    tls
}

fn acme_state(domain: &str, cache_dir: &Path, production: bool) -> AcmeState<io::Error> {
    AcmeConfig::new([domain])
        .directory_lets_encrypt(production)
        .challenge_type(UseChallenge::TlsAlpn01)
        .cache(DirCache::new(cache_dir.to_owned()))
        .state()
}

// Serves `router` over HTTPS on `address`, which also answers the TLS-ALPN-01 challenges.
pub(crate) async fn serve_https(address: SocketAddr, tls: Tls, router: Router) -> io::Result<()> {
    let listener = TcpListener::bind(address).await?.into_std()?;
    tls.bound.notify_one();
    let acceptor = RustlsAcceptor::new(tls.config).handshake_timeout(HANDSHAKE_TIMEOUT);
    axum_server::from_tcp(listener)?.acceptor(acceptor).serve(router.into_make_service()).await
}

impl Tls {
    fn new(state: &AcmeState<io::Error>) -> Self {
        Self { config: RustlsConfig::from_config(server_config(state)), bound: Arc::new(Notify::new()) }
    }
}

fn server_config(state: &AcmeState<io::Error>) -> Arc<ServerConfig> {
    // rustls-acme's resolver hands out the challenge certificate when acme-tls/1 is offered. The validation then
    // disconnects, so the HTTP server never sees a request on it.
    let mut config = ServerConfig::builder().with_no_client_auth().with_cert_resolver(state.resolver());
    config.alpn_protocols = vec![b"h2".to_vec(), b"http/1.1".to_vec(), ACME_TLS_ALPN_NAME.to_vec()];
    Arc::new(config)
}

async fn keep_cert(mut state: AcmeState<io::Error>, domain: String, cache_dir: PathBuf, tls: Tls, shutdown: CancellationToken) {
    tokio::select! {
        () = shutdown.cancelled() => return,
        () = tls.bound.notified() => {},
    }
    let mut sleep_check = interval_at(Instant::now() + SLEEP_CHECK, SLEEP_CHECK);
    let mut checked = (Instant::now(), SystemTime::now());
    loop {
        tokio::select! {
            () = shutdown.cancelled() => return,
            _ = sleep_check.tick() => {
                let now = (Instant::now(), SystemTime::now());
                // Wall-clock time passes during a sleep, but the timers' monotonic time doesn't.
                let slept = now.1.duration_since(checked.1).unwrap_or_default().saturating_sub(now.0 - checked.0);
                checked = now;
                if slept > SLEEP_TOLERANCE {
                    info!("Rescheduling the TLS certificate renewal for {domain} after the machine slept for {}s", slept.as_secs());
                    state = acme_state(&domain, &cache_dir, true);
                    if let Ok(Some(event)) = tokio::time::timeout(CERT_LOAD_TIMEOUT, state.next()).await {
                        log_event(&domain, event);
                    }
                    tls.config.reload_from_config(server_config(&state));
                }
            },
            Some(event) = state.next() => log_event(&domain, event),
        }
    }
}

fn log_event(domain: &str, event: Event<io::Error, io::Error>) {
    match event {
        Ok(EventOk::DeployedCachedCert) => info!("Loaded the stored TLS certificate for {domain}"),
        Ok(EventOk::DeployedNewCert) => info!("Received a new TLS certificate for {domain}"),
        Ok(event) => debug!("TLS certificate for {domain}: {event:?}"),
        // rustls-acme retries, waiting longer after each failure.
        Err(err) => error!("Failed to get a TLS certificate for {domain}: {err}"),
    }
}

// Answers the challenge on `tls_port` until the new certificate is saved, then exits with whether that worked.
async fn test_staging(mut state: AcmeState<io::Error>, domain: &str, tls_port: u16) -> ! {
    info!("Getting a TLS certificate for {domain} from Let's Encrypt staging, set {LETS_ENCRYPT_ENV} to use production");
    let tls = Tls::new(&state);
    let serving = serve_https(SocketAddr::new(Ipv4Addr::UNSPECIFIED.into(), tls_port), tls, Router::new());
    tokio::pin!(serving);
    let result = loop {
        tokio::select! {
            // First, so the port is bound before the order starts.
            biased;
            result = &mut serving => break Err(format!("can't serve on TLS port {tls_port}: {result:?}")),
            event = state.next() => match event {
                Some(Ok(EventOk::CertCacheStore)) => break Ok("Received"),
                // A stored staging certificate is used as it is, without a challenge.
                Some(Ok(EventOk::DeployedCachedCert)) => break Ok("Loaded the stored"),
                Some(Ok(event)) => debug!("Staging TLS certificate for {domain}: {event:?}"),
                Some(Err(err)) => break Err(err.to_string()),
                None => break Err("rustls-acme stopped".to_owned()),
            },
        }
    };
    match result {
        Ok(outcome) => {
            info!("{outcome} staging TLS certificate for {domain}, exiting");
            std::process::exit(0);
        },
        Err(err) => {
            error!("Failed to get a staging TLS certificate for {domain}, exiting: {err}");
            std::process::exit(1);
        },
    }
}
