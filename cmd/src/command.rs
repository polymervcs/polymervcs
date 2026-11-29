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
    DeleteBranch { branch_name: String },
    Find(FindArgs),
    Lock {
        #[arg(required = true)]
        paths: Vec<String>,
    },
    Locks {
        #[arg(long)]
        all: bool,
        #[arg(long)]
        mine: bool,
    },
    Signout,
    MergeFromBranch { branch_name: String },
    MergeResolve,
    RefreshPending,
    RenameBranch { branch_name: String, new_name: String },
    Signin { server_url: String, email: String, password: String },
    Status,
    Switch { branch_name: String },
    Unlock {
        #[arg(required = true)]
        paths: Vec<String>,
        #[arg(long)]
        remove: bool,
    },
    Update,
}