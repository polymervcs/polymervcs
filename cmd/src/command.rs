use clap::{Parser, Subcommand};
use url::Url;

use crate::find::FindArgs;

#[derive(Parser)]
#[command(version, about, long_about = None)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Option<Command>,
}

#[derive(Subcommand)]
pub enum Command {
    Branch { name: String, },
    Commit { message: String },
    CreateWorkspace { 
        #[arg(value_name = "NAME")]
        name: String,
        #[arg(value_name = "REPOSITORY", last = true)]
        repo_url: Url,
    },
    Find(FindArgs),
    Lock { file_name: String },
    Login { email: String, password: String, url: Url },
    Merge { branch_name: String },
    RefreshPending,
    Status,
    Switch { branch_name: String }
}