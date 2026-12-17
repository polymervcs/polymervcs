use std::{convert::Infallible, fs, io, net::{Ipv4Addr, SocketAddr}, path::{Path, PathBuf}, sync::Arc, time::{Duration, SystemTime}};

use anyhow::Context;
use axum::{Router, http::{HeaderValue, Uri, header::STRICT_TRANSPORT_SECURITY}, response::Redirect};
use axum_server::tls_rustls::{RustlsAcceptor, RustlsConfig};
use dioxus::logger::tracing::{debug, error, info, warn};
use futures_util::StreamExt;
use rustls_acme::{AcmeConfig, AcmeState, Event, EventOk, UseChallenge, acme::ACME_TLS_ALPN_NAME, caches::DirCache, rustls::{self, ServerConfig, pki_types::{CertificateDer, PrivateKeyDer, pem::PemObject}}};
use tokio::{net::TcpListener, sync::{Notify, watch}, time::{Instant, interval_at}};
use tower_http::set_header::SetResponseHeaderLayer;
use url::Url;

use crate::{http3, serverconfig::{certwardenconfig::CertWarden, tlstype::TLSType}};

const CERT_DIR: &str = "cert";
const HANDSHAKE_TIMEOUT: Duration = Duration::from_secs(10);
const SLEEP_CHECK: Duration = Duration::from_secs(60 * 60);
const SLEEP_TOLERANCE: Duration = Duration::from_secs(60);
const CERT_LOAD_TIMEOUT: Duration = Duration::from_secs(10);
const CERT_WARDEN_CHECK: Duration = Duration::from_secs(60 * 60);
const CERT_WARDEN_CONNECT_TIMEOUT: Duration = Duration::from_secs(10);
const CERT_WARDEN_TIMEOUT: Duration = Duration::from_secs(30);
// Browsers that have seen it go straight to HTTPS for a year, even from an http:// link, which is safe since domain
// names are only ever served over TLS. Subdomains aren't covered, since they may be served by something else.
const HSTS: &str = "max-age=31536000";

// Serves the certificate, which with Let's Encrypt is the one rustls-acme keeps, answering its TLS-ALPN-01 challenges.
#[derive(Clone)]
pub(crate) struct Tls {
    config: RustlsConfig,
    // HTTP/3's QUIC endpoint takes each new certificate from here.
    quic: watch::Sender<quinn::ServerConfig>,
    // Notified once the TLS port is bound, so no challenge is triggered before something can answer it.
    bound: Arc<Notify>,
}

// Gets the certificate for `domain` from Let's Encrypt once `serve_https` listens on the TLS port, and keeps it renewed.
// With the staging server, it only reports whether getting a certificate on `tls_port` worked, then exits.
// With a custom certificate, it's loaded from the cert folder. With Cert Warden, it's downloaded from there, and checked
// for renewals.
pub(crate) async fn manage_cert(server_dir: &Path, domain: &str, tls_port: u16, tls_type: TLSType, cert_warden: Option<&CertWarden>) -> Result<Tls, anyhow::Error> {
    let cert_dir = server_dir.join(CERT_DIR);
    let production = match tls_type {
        TLSType::Custom => return load_custom_cert(&cert_dir, domain),
        TLSType::CertWarden => {
            let cert_warden = cert_warden.context("tls_type CertWarden needs the cert_warden_* settings")?;
            return load_cert_warden_cert(&cert_dir, domain, cert_warden).await;
        },
        TLSType::LetsEncryptStaging => false,
        TLSType::LetsEncryptProduction => true,
    };
    let state = acme_state(domain, &cert_dir, production);
    if !production {
        test_staging(state, domain, tls_port).await
    }
    let tls = Tls::new(acme_server_config(&state));
    tokio::spawn(keep_cert(state, domain.to_owned(), cert_dir, tls.clone()));
    Ok(tls)
}

fn load_custom_cert(cert_dir: &Path, domain: &str) -> Result<Tls, anyhow::Error> {
    let cert_path = cert_dir.join(format!("{domain}.crt"));
    let key_path = cert_dir.join(format!("{domain}.key"));
    let certs = CertificateDer::pem_file_iter(&cert_path)
        .and_then(|certs| certs.collect::<Result<Vec<_>, _>>())
        .with_context(|| format!("Failed to read the TLS certificate {}", cert_path.display()))?;
    let key = PrivateKeyDer::from_pem_file(&key_path)
        .with_context(|| format!("Failed to read the TLS key {}", key_path.display()))?;
    let config = cert_server_config(certs, key)
        .with_context(|| format!("Failed to use the TLS certificate {} with the key {}", cert_path.display(), key_path.display()))?;
    info!("Loaded the TLS certificate for {domain} from {}", cert_path.display());
    Ok(Tls::new(config))
}

// Serves the first of `certs`, followed by its chain, which also checks that `key` is its private key.
fn cert_server_config(certs: Vec<CertificateDer<'static>>, key: PrivateKeyDer<'static>) -> Result<ServerConfig, rustls::Error> {
    let mut config = ServerConfig::builder().with_no_client_auth().with_single_cert(certs, key)?;
    config.alpn_protocols = vec![b"h2".to_vec(), b"http/1.1".to_vec()];
    Ok(config)
}

// Downloads the certificate from Cert Warden, then checks it for renewals. A copy is kept in the cert folder, which is
// served when Cert Warden can't be reached at startup.
async fn load_cert_warden_cert(cert_dir: &Path, domain: &str, cert_warden: &CertWarden) -> Result<Tls, anyhow::Error> {
    if cert_warden.url.scheme() == "http" {
        warn!("Downloading the TLS private key for {domain} from Cert Warden over plain HTTP; use its HTTPS port unless it's on a private network");
    }
    let client = reqwest::Client::builder()
        .connect_timeout(CERT_WARDEN_CONNECT_TIMEOUT)
        .timeout(CERT_WARDEN_TIMEOUT)
        .build()
        .context("Failed to build the HTTP client for Cert Warden")?;
    let stored_path = cert_dir.join(format!("{domain}.certwarden.pem"));
    let (pem, config) = match download_cert_warden_cert(&client, cert_warden, domain).await {
        Ok(downloaded) => {
            info!("Downloaded the TLS certificate for {domain} from Cert Warden");
            store_cert_warden_cert(&stored_path, &downloaded.0);
            downloaded
        },
        Err(err) => {
            let stored = fs::read(&stored_path).ok().and_then(|pem| Some((pem_server_config(&pem).ok()?, pem)));
            let Some((config, pem)) = stored else {
                return Err(err.context(format!("Failed to download the TLS certificate for {domain} from Cert Warden, and none is stored in {}", stored_path.display())));
            };
            warn!("Serving the stored TLS certificate for {domain} until Cert Warden can be reached: {err:#}");
            (pem, config)
        },
    };
    let tls = Tls::new(config);
    tokio::spawn(keep_cert_warden_cert(client, cert_warden.clone(), domain.to_owned(), stored_path, pem, tls.clone()));
    Ok(tls)
}

// Downloads the private key, certificate and chain as one PEM, returning it with the config that serves it.
async fn download_cert_warden_cert(client: &reqwest::Client, cert_warden: &CertWarden, domain: &str) -> Result<(Vec<u8>, ServerConfig), anyhow::Error> {
    let mut url = cert_warden.url.clone();
    // `CertWarden::new` checked that the URL can have a path.
    url.path_segments_mut().map_err(|()| anyhow::anyhow!("The Cert Warden URL {} can't have a path", cert_warden.url))?
        .pop_if_empty()
        .extend(["certwarden", "api", "v1", "download", "privatecertchains", cert_warden.cert_name.as_deref().unwrap_or(domain)]);
    // The combined download takes both keys, joined by a dot.
    let mut api_keys = HeaderValue::try_from(format!("{}.{}", cert_warden.cert_api_key, cert_warden.key_api_key))
        .context("The Cert Warden API keys can't be sent in a header")?;
    api_keys.set_sensitive(true);
    let pem = client.get(url.clone()).header("X-API-Key", api_keys)
        .send().await?
        .error_for_status()?
        .bytes().await?
        .to_vec();
    let config = pem_server_config(&pem).with_context(|| format!("Cert Warden sent an unusable TLS certificate from {url}"))?;
    Ok((pem, config))
}

// Serves the certificate and chain in `pem`, with the private key that's also in it.
fn pem_server_config(pem: &[u8]) -> Result<ServerConfig, anyhow::Error> {
    let certs = CertificateDer::pem_slice_iter(pem).collect::<Result<Vec<_>, _>>().context("Failed to read its certificates")?;
    if certs.is_empty() {
        anyhow::bail!("It has no certificate");
    }
    let key = PrivateKeyDer::from_pem_slice(pem).context("Failed to read its private key")?;
    Ok(cert_server_config(certs, key)?)
}

// Written to a temporary file first, so a failed write never leaves a broken copy. Only the server can read it, since
// it holds the private key.
fn store_cert_warden_cert(path: &Path, pem: &[u8]) {
    let temp_path = path.with_extension("pem.tmp");
    let stored = (|| {
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent)?;
        }
        let mut options = fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        io::Write::write_all(&mut options.open(&temp_path)?, pem)?;
        fs::rename(&temp_path, path)
    })();
    if let Err(err) = stored {
        error!("Failed to store the TLS certificate from Cert Warden in {}: {err}", path.display());
    }
}

// Serves each new certificate Cert Warden has, once it's renewed.
async fn keep_cert_warden_cert(client: reqwest::Client, cert_warden: CertWarden, domain: String, stored_path: PathBuf, mut pem: Vec<u8>, tls: Tls) {
    let mut checks = interval_at(Instant::now() + CERT_WARDEN_CHECK, CERT_WARDEN_CHECK);
    loop {
        checks.tick().await;
        match download_cert_warden_cert(&client, &cert_warden, &domain).await {
            Ok((new_pem, _)) if new_pem == pem => debug!("The TLS certificate for {domain} from Cert Warden hasn't changed"),
            Ok((new_pem, config)) => {
                tls.set_config(config);
                store_cert_warden_cert(&stored_path, &new_pem);
                pem = new_pem;
                info!("Received a new TLS certificate for {domain} from Cert Warden");
            },
            Err(err) => error!("Failed to check Cert Warden for a new TLS certificate for {domain}: {err:#}"),
        }
    }
}

fn acme_state(domain: &str, cache_dir: &Path, production: bool) -> AcmeState<io::Error> {
    AcmeConfig::new([domain])
        .directory_lets_encrypt(production)
        .challenge_type(UseChallenge::TlsAlpn01)
        .cache(DirCache::new(cache_dir.to_owned()))
        .state()
}

// Serves `router` over HTTP/3 on UDP `address`, which is what pvcs clients use, and over HTTPS on the same TCP port,
// which browsers start on and which answers the TLS-ALPN-01 challenges.
pub(crate) async fn serve_https(address: SocketAddr, tls: Tls, router: Router) -> io::Result<()> {
    let listener = TcpListener::bind(address).await?.into_std()?;
    tls.bound.notify_one();
    let acceptor = RustlsAcceptor::new(tls.config.clone()).handshake_timeout(HANDSHAKE_TIMEOUT);
    let router = router.layer(SetResponseHeaderLayer::if_not_present(STRICT_TRANSPORT_SECURITY, HeaderValue::from_static(HSTS)));
    let mut quic_configs = tls.quic.subscribe();
    let quic_config = quic_configs.borrow_and_update().clone();
    let endpoint = http3::bind(address, quic_config).await
        .map_err(|err| io::Error::new(err.kind(), format!("UDP port {} for HTTP/3 isn't available: {err}", address.port())))?;
    let https = axum_server::from_tcp(listener)?.acceptor(acceptor).serve(http3::advertise(router.clone()).into_make_service());
    tokio::select! {
        result = https => result,
        () = http3::serve(endpoint, quic_configs, router) => Ok(()),
    }
}

// Answers plain HTTP on `address` only with a redirect to the same path on `public_url`, so clients that still have an
// http:// URL move to HTTPS before sending anything else. HTTPS keeps serving without the port.
pub(crate) async fn redirect_to_https(address: SocketAddr, public_url: Url) -> Infallible {
    match TcpListener::bind(address).await {
        Ok(listener) => {
            let redirect = Router::new().fallback(move |uri: Uri| std::future::ready(Redirect::permanent(https_url(&public_url, &uri).as_str())));
            if let Err(err) = axum::serve(listener, redirect).await {
                error!("Stopped redirecting HTTP on port {} to HTTPS: {err}", address.port());
            }
        },
        Err(err) => error!("Not redirecting HTTP on port {} to HTTPS, it isn't available: {err}", address.port()),
    }
    std::future::pending().await
}

fn https_url(public_url: &Url, uri: &Uri) -> Url {
    let mut url = public_url.clone();
    url.set_path(uri.path());
    url.set_query(uri.query());
    url
}

impl Tls {
    fn new(config: ServerConfig) -> Self {
        Self {
            config: RustlsConfig::from_config(Arc::new(config.clone())),
            quic: watch::Sender::new(http3::quic_config(config)),
            bound: Arc::new(Notify::new()),
        }
    }

    fn reload(&self, state: &AcmeState<io::Error>) {
        self.set_config(acme_server_config(state));
    }

    // New connections, over HTTPS and HTTP/3, get `config`'s certificate.
    fn set_config(&self, config: ServerConfig) {
        self.config.reload_from_config(Arc::new(config.clone()));
        self.quic.send_replace(http3::quic_config(config));
    }
}

fn acme_server_config(state: &AcmeState<io::Error>) -> ServerConfig {
    // rustls-acme's resolver hands out the challenge certificate when acme-tls/1 is offered. The validation then
    // disconnects, so the HTTP server never sees a request on it.
    let mut config = ServerConfig::builder().with_no_client_auth().with_cert_resolver(state.resolver());
    config.alpn_protocols = vec![b"h2".to_vec(), b"http/1.1".to_vec(), ACME_TLS_ALPN_NAME.to_vec()];
    config
}

async fn keep_cert(mut state: AcmeState<io::Error>, domain: String, cache_dir: PathBuf, tls: Tls) {
    tls.bound.notified().await;
    let mut sleep_check = interval_at(Instant::now() + SLEEP_CHECK, SLEEP_CHECK);
    let mut checked = (Instant::now(), SystemTime::now());
    loop {
        tokio::select! {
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
                    tls.reload(&state);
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
    info!("Getting a TLS certificate for {domain} from Let's Encrypt staging, set tls_type to LetsEncryptProduction in the config to use production");
    let tls = Tls::new(acme_server_config(&state));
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
