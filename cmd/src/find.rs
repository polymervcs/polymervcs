use clap::{Args, Subcommand};

#[derive(Debug, Args)]
#[command(args_conflicts_with_subcommands = true)]
pub struct FindArgs {
    #[command(subcommand)]
    pub command: FindCommands
}

#[derive(Debug, Subcommand)]
pub enum FindCommands {
    /// List all branches on the server
    Branches,
    /// List all commits, with their IDs and messages
    Commits,
}
