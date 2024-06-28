mod command;
mod find;

use std::env;

use clap::Parser;
use command::Command;
use common::{client::{createworkspace::{create_workspace, CreateWorkspaceArgs}, login::{login, LoginArgs}}, db::{op::{branch::branch, commit::commit, findbranches::find_branches, findlocks::find_locks, lock::lock, merge::merge, open::open, refreshpending::refresh_pending, status::status, switch::switch}, MODELS}, vcerror::VCError};
use find::FindCommands;

#[tokio::main]
async fn main() -> Result<(), VCError> {
    let cli = command::Cli::parse();

    if let Some(command) = cli.command {
        run_command(&command).await
    } else {
        Err(VCError::CommitError("No Commands Run!".to_owned()))
    }
}

async fn run_command(command: &Command) -> Result<(), VCError> {
    let current_dir = env::current_dir()?;
    let db_path = current_dir.join("vc.db");
    let blob_path = current_dir.join("blobs");
    
    match command {
        Command::Branch { name } => { 
            let db = open(&db_path, &MODELS)?;
            branch(&db, &name)
        },
        Command::Commit { message } => { 
            let db = open(&db_path, &MODELS)?;
            commit(&db, &blob_path, &message)
        },
        Command::CreateWorkspace { name, repo_url } => {
             create_workspace(CreateWorkspaceArgs{ name: name.clone(), repo_url: repo_url.clone(), dir: current_dir }).await
        },
        Command::Find(find) => { match find.command {
            FindCommands::Branches => { 
                let db = open(&db_path, &MODELS)?;

                for branch_name in find_branches(&db)? {
                    println!("\t{}", branch_name);
                }
                Ok(())
            },
            FindCommands::Commits => { 
                let db = open(&db_path, &MODELS)?;
                for file_path in find_locks(&db)? {
                    println!("\t{}", file_path);
                }
                Ok(())
            },
        }},
        Command::Lock { file_name } => { 
            let db = open(&db_path, &MODELS)?;
            lock(&db, &file_name)
        },
        Command::Login { email, password, url } => {
            login(LoginArgs { email: email.clone(), password: password.clone() }, &url).await
        },
        Command::Merge { branch_name } => { 
            let db = open(&db_path, &MODELS)?;
            merge(&db, &blob_path, &branch_name)
        },
        Command::RefreshPending => { 
            let db = open(&db_path, &MODELS)?;
            refresh_pending(&db)
        },
        Command::Status => { 
            let db = open(&db_path, &MODELS)?;
            status(&db)
        },
        Command::Switch { branch_name } => { 
            let db = open(&db_path, &MODELS)?;
            switch(&db, &branch_name)
        },
    }
}
