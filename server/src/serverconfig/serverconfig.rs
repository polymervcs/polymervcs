use figment::{Figment, providers::Env};
use url::Url;

use crate::serverconfig::{cli::Cli, logintype::LoginType, s3config::S3, smtpconfig::SMTP};

#[derive(Debug)]
pub(crate) struct ServerConfig {
    pub login_type: LoginType,
    pub port: u16,
    pub base_url: Url,
    pub smtp: Option<SMTP>,
    pub s3: Option<S3>,
}

impl ServerConfig {
    pub fn new() -> Result<Self, anyhow::Error> {
        let cli: Cli = Figment::new()
            .merge(Env::raw())
            //.merge(Serialized::defaults(Cli::parse()))
            .extract()?;

        let port = cli.port.unwrap_or(8080);

        Ok(ServerConfig {
            login_type: cli.login_type.unwrap_or_default(),
            port,
            base_url: match cli.base_url {
                Some(base_url) => base_url,
                None => Url::parse(&format!("http://localhost:{port}"))?,
            },
            smtp: SMTP::new(cli.smtp_server_url, cli.smtp_username, cli.smtp_password),
            s3: S3::new(cli.s3_endpoint, cli.s3_bucket_name, cli.s3_access_key_id, cli.s3_secret_access_key, cli.s3_region, cli.s3_prefix),
        })
    }
}