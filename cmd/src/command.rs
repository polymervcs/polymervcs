use clap::{Parser, Subcommand};

#[derive(Parser)]
#[command(version, about, long_about = None)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Option<Command>,
}

#[derive(Subcommand)]
pub enum Command {
    Branch {
        name: String,
    },
    Commit {
        message: String,
    },
    Create {
        path: String,
    },
    RefreshPending,
    Status,
    Switch {
        branch_name: String,
    }
}