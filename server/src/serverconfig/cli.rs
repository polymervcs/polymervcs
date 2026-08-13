use clap::Parser;
use serde::{Deserialize, Serialize};
use url::Url;

use crate::serverconfig::logintype::LoginType;

#[derive(Debug, Parser, Serialize, Deserialize)]
#[command(version, about, long_about = None)]
pub(crate) struct Cli {
    #[arg(long)]
    pub login_type: Option<LoginType>,
    
    #[arg(long)]
    pub port: Option<u16>,

    #[arg(long)]
    pub base_url: Option<Url>,

    #[arg(long)]
    pub smtp_server_url: Option<String>,
    #[arg(long)]
    pub smtp_username: Option<String>,
    #[arg(long)]
    pub smtp_password: Option<String>,

    #[arg(long)]
    pub s3_endpoint: Option<String>,
    #[arg(long)]
    pub s3_bucket_name: Option<String>,    
    #[arg(long)]
    pub s3_access_key_id: Option<String>,
    #[arg(long)]
    pub s3_secret_access_key: Option<String>,
    #[arg(long)]
    pub s3_region: Option<String>,
    #[arg(long)]
    pub s3_prefix: Option<String>,
}