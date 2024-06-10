mod command;
mod find;

use clap::Parser;
use command::Command;
use common::{db::op::{branch::branch, commit::commit, create::create, findbranches::find_branches, findlocks::find_locks, lock::lock, merge::merge, refreshpending::refresh_pending, status::status, switch::switch}, vcerror::VCError};
use find::FindCommands;

fn main() -> Result<(), VCError> {
    let cli = command::Cli::parse();

    return if let Some(command) = cli.command {
        run_command(&command)
    } else {
        Err(VCError::CommitError("No Commands Run!".to_owned()))
    }
}

fn run_command(command: &Command) -> Result<(), VCError> {
    match command {
        Command::Branch { name } => branch(&name),
        Command::Commit { message } => commit(&message),
        Command::Create { path } => create(path),
        Command::Find(find) => { match find.command {
            FindCommands::Branches => {
                for branch_name in find_branches()? {
                    println!("\t{}", branch_name);
                }
                Ok(())
            },
            FindCommands::Commits => {
                for file_path in find_locks()? {
                    println!("\t{}", file_path);
                }
                Ok(())
            },
        }},
        Command::Lock { file_name } => lock(&file_name),
        Command::Merge { branch_name } => merge(&branch_name),
        Command::RefreshPending => refresh_pending(),
        Command::Status => status(),
        Command::Switch { branch_name } => switch(&branch_name),
    }
}
