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
    CreateWorkspace { repository_url: Url, name: String, },
    Find(FindArgs),
    Lock { file_name: String },
    Logout { url: Url },
    Merge { branch_name: String },
    MergeResolve,
    RefreshPending,
    Register { url: Url, email: String, password: String },
    Signin { url: Url, email: String, password: String },
    Status,
    Switch { branch_name: String }
}