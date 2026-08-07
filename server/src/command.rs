use std::fmt::{Display, Formatter};

use clap::{Parser, ValueEnum};

#[derive(Debug, Clone, ValueEnum)]
pub(crate) enum LoginType {
    SelfManaged,
    PolymerVCS,
}

impl Display for LoginType {
    fn fmt(&self, f: &mut Formatter<'_>) -> std::fmt::Result {
        self.to_possible_value()
            .expect("no values are skipped")
            .get_name()
            .fmt(f)
    }
}

#[derive(Parser, Debug)]
#[command(version, about, long_about = None)]
pub(crate) struct Cli {
    #[arg(long, default_value_t = LoginType::SelfManaged)]
    pub login_type: LoginType,
    
    #[arg(short, long, default_value_t = 3000)]
    pub port: u16,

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