mod command;

use clap::Parser;
use command::Command;
use common::{db::op::{branch::branch, commit::commit, create::create, refreshpending::refresh_pending, status::status, switch::switch}, vcerror::VCError};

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
        Command::Branch { name } => branch(&name),
        Command::Commit { message } => commit(&message),
        Command::Create { path } => create(path),
        Command::RefreshPending => refresh_pending(),
        Command::Status => status(),
        Command::Switch { branch_name } => switch(&branch_name),
    }
}
