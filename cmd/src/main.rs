mod command;

use clap::Parser;
use command::Command;
use common::{db::op::{commit::commit, refreshpending::refresh_pending, status::status}, op::create::create, vcerror::VCError};

fn main() {
    let cli = command::Cli::parse();

    if let Some(command) = cli.command {
        match run_command(&command) {
            Ok(_) => (),
            Err(err) => {
                eprintln!("{err}");
            },
        }

    } else {
        eprintln!("No Commands Run!")
    }
}

fn run_command(command: &Command) -> Result<(), VCError> {
    match command {
        Command::Commit { message } => commit(&message),
        Command::Create { path } => { create(path) },
        Command::RefreshPending => { refresh_pending() },
        Command::Status => { status() },
    }
}
