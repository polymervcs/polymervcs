use clap::{Parser, Subcommand};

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
    Create { path: String },
    Find(FindArgs),
    Lock { file_name: String },
    Merge{ branch_name: String },
    RefreshPending,
    Status,
    Switch { branch_name: String }
}