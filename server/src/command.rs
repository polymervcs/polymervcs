use clap::Parser;

#[derive(Parser, Debug)]
#[command(version, about, long_about = None)]
pub struct Cli {
    #[arg(short, long, default_value_t = 3000)]
    pub port: u16,

    #[arg(long,                   requires="s3_bucket_name", requires="s3_access_key_id", requires="s3_secret_access_key")]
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