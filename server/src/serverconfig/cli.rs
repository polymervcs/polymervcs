use clap::Parser;
use serde::{Deserialize, Serialize};
use url::Url;

use crate::serverconfig::{tlstype::TLSType, logintype::LoginType};

#[derive(Debug, Default, Parser, Serialize, Deserialize)]
#[command(name = "pvcsserver", version, about, long_about = None)]
pub(crate) struct Cli {
    #[arg(long)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub port: Option<u16>,

    #[arg(long)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tls_domain: Option<String>,
    #[arg(long)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tls_port: Option<u16>,
    #[arg(long)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tls_type: Option<TLSType>,

    #[arg(long)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cert_warden_url: Option<Url>,
    #[arg(long)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cert_warden_cert_name: Option<String>,
    #[arg(long)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cert_warden_cert_api_key: Option<String>,
    #[arg(long)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cert_warden_key_api_key: Option<String>,

    #[arg(long)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub login_type: Option<LoginType>,

    #[arg(long)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub base_url: Option<Url>,

    #[arg(long)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub smtp_server_url: Option<String>,
    #[arg(long)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub smtp_username: Option<String>,
    #[arg(long)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub smtp_password: Option<String>,

    #[arg(long)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub s3_endpoint: Option<String>,
    #[arg(long)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub s3_bucket_name: Option<String>,    
    #[arg(long)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub s3_access_key_id: Option<String>,
    #[arg(long)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub s3_secret_access_key: Option<String>,
    #[arg(long)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub s3_region: Option<String>,
    #[arg(long)]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub s3_prefix: Option<String>,

    #[arg(long, num_args = 0..=1, default_missing_value = "true")]
    #[serde(skip_serializing_if = "Option::is_none")]
    pub webhook_private_addresses: Option<bool>,
}
