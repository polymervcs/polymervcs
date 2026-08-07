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
    
    #[arg(long,                             requires="stmp_username", requires="stmp_password")]
    pub stmp_server_url: Option<Url>,
    #[arg(long, requires="stmp_server_url",                           requires="stmp_password")]
    pub stmp_username: Option<String>,
    #[arg(long, requires="stmp_server_url", requires="stmp_username",                         )]
    pub stmp_password: Option<String>,

    #[arg(long,                         requires="s3_bucket_name", requires="s3_access_key_id", requires="s3_secret_access_key")]
    pub s3_endpoint: Option<String>,
    #[arg(long, requires="s3_endpoint",                            requires="s3_access_key_id", requires="s3_secret_access_key")]
    pub s3_bucket_name: Option<String>,    
    #[arg(long, requires="s3_endpoint", requires="s3_bucket_name",                              requires="s3_secret_access_key")]
    pub s3_access_key_id: Option<String>,
    #[arg(long, requires="s3_endpoint", requires="s3_bucket_name", requires="s3_access_key_id",                                )]
    pub s3_secret_access_key: Option<String>,
    #[arg(long, requires="s3_endpoint", requires="s3_bucket_name", requires="s3_access_key_id", requires="s3_secret_access_key")]
    pub s3_region: Option<String>,
    #[arg(long, requires="s3_endpoint", requires="s3_bucket_name", requires="s3_access_key_id", requires="s3_secret_access_key")]
    pub s3_prefix: Option<String>,
}