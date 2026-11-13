use clap::{Parser, Subcommand};

use crate::find::FindArgs;

#[derive(Parser)]
#[command(name = "pvcs", version, about, long_about = None)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Option<Command>,
}

#[derive(Subcommand)]
pub enum Command {
    Branch { name: String, },
    Commit { message: String },
    CreateWorkspace { server_url: String, name: String },
    Find(FindArgs),
    Lock { file_name: String },
    Signout,
    MergeFromBranch { branch_name: String },
    MergeResolve,
    RefreshPending,
    Signin { server_url: String, email: String, password: String },
    Status,
    Switch { branch_name: String },
    Update,
}