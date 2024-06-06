use clap::{command, Args, Subcommand};

#[derive(Debug, Args)]
#[command(args_conflicts_with_subcommands = true)]
pub struct FindArgs {
    #[command(subcommand)]
    pub command: FindCommands
}


#[derive(Debug, Subcommand)]
pub enum FindCommands {
    Branches,
    Commits,
}