use std::{ffi::OsStr, fs, io::Write, path::{Path, PathBuf}, time::Duration};

use anyhow::Context;
use clap::Parser;
use dioxus::logger::tracing::{error, warn};
use figment::{Figment, providers::{Env, Serialized}};
use hotswap_config::prelude::{HotswapConfig, ValidationError};
use common::{auth::validation::serverurl::needs_tls, server_dir};
use notify::{RecursiveMode, Watcher};
use serde::{Deserialize, Serialize};
use tokio::sync::mpsc;
use url::{Host, Url};

use crate::serverconfig::{cli::Cli, logintype::LoginType, s3config::S3, smtpconfig::SMTP};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
// Fields missing from the saved config take their defaults.
#[serde(default)]
pub(crate) struct ServerConfig {
    pub port: u16,
    pub tls_domain: Option<String>,
    pub tls_port: u16,
    pub login_type: LoginType,
    pub base_url: Url,
    pub smtp: Option<SMTP>,
    pub s3: Option<S3>,
}

impl Default for ServerConfig {
    fn default() -> Self {
        Self {
            port: 3000,
            tls_domain: None,
            tls_port: 443,
            login_type: LoginType::default(),
            base_url: Url::parse("http://localhost").unwrap(),
            smtp: None,
            s3: None,
        }
    }
}

impl ServerConfig {
    pub fn path() -> PathBuf {
        server_dir().join("config.json")
    }

    // Valid environment and CLI arguments are saved over the config, which is then read back.
    // Environment variables override the saved config, and CLI arguments override both.
    // The result reloads whenever the file changes; a change that doesn't parse or validate is ignored.
    pub async fn load() -> Result<HotswapConfig<Self>, anyhow::Error> {
        // Parsed first so --help and --version work even when the saved config doesn't load.
        let args = Cli::parse();
        let config_path = Self::path();
        if !config_path.try_exists()? {
            Self::default().write(&config_path)?;
        }
        let config = HotswapConfig::builder()
            .with_file(&config_path)
            .with_validation(Self::validate)
            .build::<Self>()
            .await
            .with_context(|| format!("Failed to read server config {}", config_path.display()))?;

        let cli: Cli = Figment::new()
            .merge(Serialized::defaults(Cli::from(Self::clone(&config.get()))))
            .merge(Env::raw())
            .merge(Serialized::defaults(args))
            .extract()?;
        Self::try_from(cli)?.write(&config_path)?;
        config.reload().await.with_context(|| format!("Failed to read server config {}", config_path.display()))?;
        Self::watch(config.clone(), &config_path)?;
        Ok(config)
    }

    // hotswap-config's own watcher follows the file itself, and stops seeing changes once an editor replaces the
    // file on save, so the folder is watched instead.
    fn watch(config: HotswapConfig<Self>, config_path: &Path) -> Result<(), anyhow::Error> {
        let (changed_tx, mut changed_rx) = mpsc::unbounded_channel();
        let file_name = config_path.file_name().map(OsStr::to_os_string);
        let mut watcher = notify::recommended_watcher(move |event: notify::Result<notify::Event>| {
            if let Ok(event) = event
                && (event.kind.is_create() || event.kind.is_modify() || event.kind.is_remove())
                && event.paths.iter().any(|path| path.file_name() == file_name.as_deref())
            {
                let _ = changed_tx.send(());
            }
        })?;
        let folder = config_path.parent().context("The server config path has no folder")?;
        watcher.watch(folder, RecursiveMode::NonRecursive).with_context(|| format!("Failed to watch {}", folder.display()))?;

        tokio::spawn(async move {
            // Watching stops when the watcher is dropped.
            let _watcher = watcher;
            while changed_rx.recv().await.is_some() {
                // Editors save in several steps, so let them finish.
                tokio::time::sleep(Duration::from_millis(500)).await;
                while changed_rx.try_recv().is_ok() {}
                if let Err(err) = config.reload().await {
                    error!("Ignoring the changed server config: {err}");
                }
            }
        });
        Ok(())
    }

    // HTTPS is served on tls_port with a certificate, otherwise HTTP on port.
    pub fn listen_port(&self) -> u16 {
        if self.tls_domain.is_some() { self.tls_port } else { self.port }
    }

    // The URL clients reach this server at.
    pub fn public_url(&self) -> Url {
        // TLS-ALPN-01 challenges only reach port 443, whatever tls_port is mapped from.
        if let Some(domain) = &self.tls_domain {
            // `validate` checked the domain.
            return Url::parse(&format!("https://{domain}")).unwrap();
        }
        let mut url = self.base_url.clone();
        // `validate` checked that base_url can take a port, and is an IP address, which is never served over TLS.
        let _ = url.set_port(Some(self.port));
        let _ = url.set_scheme("http");
        url
    }

    fn validate(&self) -> Result<(), ValidationError> {
        if self.base_url.clone().set_port(None).is_err() {
            return Err(ValidationError::custom(format!("base_url {} must be an http(s) URL with a host", self.base_url)));
        }
        if let Some(domain) = &self.tls_domain && !Self::is_cert_domain(domain) {
            return Err(ValidationError::custom(format!("tls_domain {domain} must be a single domain name, without wildcards")));
        }
        // Domain names are only served over TLS.
        if self.tls_domain.is_none() && self.base_url.host().is_some_and(|host| needs_tls(&host)) {
            return Err(ValidationError::custom(format!("base_url {} is a domain name, which needs TLS: set tls_domain to it, or use the server's IP address", self.base_url)));
        }
        Ok(())
    }

    // A non-wildcard domain name, as `normalize_domain` leaves it. Host::parse lets through characters like `*` and `,`.
    fn is_cert_domain(domain: &str) -> bool {
        matches!(Host::parse(domain), Ok(Host::Domain(parsed)) if parsed == domain)
            && domain.contains('.')
            && !domain.ends_with(".localhost")
            && domain.split('.').all(|label| !label.is_empty() && label.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'-'))
    }

    // Lowercases and punycode-encodes a domain name. IP addresses and wildcards are left for `validate` to reject.
    fn normalize_domain(domain: &str) -> String {
        let domain = domain.trim().trim_end_matches('.');
        match Host::parse(domain) {
            Ok(Host::Domain(domain)) => domain,
            _ => domain.to_owned(),
        }
    }

    fn write(&self, config_path: &PathBuf) -> Result<(), anyhow::Error> {
        if let Some(parent) = config_path.parent() {
            fs::create_dir_all(parent).with_context(|| format!("Failed to create {}", parent.display()))?;
        }
        let config_str = serde_json::to_string_pretty(self)?;
        let mut options = fs::OpenOptions::new();
        options.write(true).create(true).truncate(true);
        // May hold SMTP/S3 secrets.
        #[cfg(unix)]
        std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
        options.open(config_path)
            .and_then(|mut file| file.write_all(config_str.as_bytes()))
            .with_context(|| format!("Failed to write server config {}", config_path.display()))
    }
}

impl TryFrom<Cli> for ServerConfig {
    type Error = anyhow::Error;

    fn try_from(cli: Cli) -> Result<Self, Self::Error> {
        let defaults = Self::default();
        let mut base_url = cli.base_url.unwrap_or(defaults.base_url);
        // The port comes from `port`; see `public_url`.
        if base_url.port().is_some() {
            warn!("Ignoring the port in base_url {base_url}; links use the server's port instead");
        }
        // Only fails for URLs `validate` rejects.
        let _ = base_url.set_port(None);

        let config = ServerConfig {
            port: cli.port.unwrap_or(defaults.port),
            tls_domain: cli.tls_domain.map(|domain| Self::normalize_domain(&domain)).filter(|domain| !domain.is_empty()),
            tls_port: cli.tls_port.unwrap_or(defaults.tls_port),
            login_type: cli.login_type.unwrap_or(defaults.login_type),
            base_url,
            smtp: SMTP::new(cli.smtp_server_url, cli.smtp_username, cli.smtp_password),
            s3: S3::new(cli.s3_endpoint, cli.s3_bucket_name, cli.s3_access_key_id, cli.s3_secret_access_key, cli.s3_region, cli.s3_prefix),
        };
        config.validate()?;
        Ok(config)
    }
}

impl From<ServerConfig> for Cli {
    fn from(config: ServerConfig) -> Self {
        let (smtp_server_url, smtp_username, smtp_password) = config.smtp
            .map(|smtp| (Some(smtp.server_url), Some(smtp.username.to_string()), Some(smtp.password)))
            .unwrap_or_default();
        let (s3_endpoint, s3_bucket_name, s3_access_key_id, s3_secret_access_key, s3_region, s3_prefix) = config.s3
            .map(|s3| (Some(s3.endpoint), Some(s3.bucket_name), Some(s3.access_key_id), Some(s3.secret_access_key), s3.region, s3.prefix))
            .unwrap_or_default();
        Cli {
            port: Some(config.port),
            tls_domain: config.tls_domain,
            tls_port: Some(config.tls_port),
            login_type: Some(config.login_type),
            base_url: Some(config.base_url),
            smtp_server_url,
            smtp_username,
            smtp_password,
            s3_endpoint,
            s3_bucket_name,
            s3_access_key_id,
            s3_secret_access_key,
            s3_region,
            s3_prefix,
        }
    }
}
