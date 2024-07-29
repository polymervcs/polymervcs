mod command;
mod find;

use std::env;

use clap::Parser;
use command::Command;
use common::{client::{branch::branch, commit::commit, createworkspace::{create_workspace, CreateWorkspaceArgs}, login::login, logout::logout, merge::merge, register::{register, RegisterArgs}}, db::op::{findbranches::find_branches, findlocks::find_locks, lock::lock}, pvcserror::PVCSError, workspace::op::{refreshpending::refresh_pending, status::status, switch::switch, updatedb::update_db}, BLOBS_DIR, DB_PATH, ROOT_DIR, WORKSPACE_DB_PATH};
use find::FindCommands;

#[tokio::main]
async fn main() -> Result<(), PVCSError> {
    let cli = command::Cli::parse();

    if let Some(command) = cli.command {
        run_command(&command).await
    } else {
        Err(PVCSError::CommitError("No Commands Run!".to_owned()))
    }
}

async fn run_command(command: &Command) -> Result<(), PVCSError> {
    let current_dir = env::current_dir()?;
    let db_path = current_dir.join(ROOT_DIR).join(DB_PATH);
    let workspace_path = current_dir.join(ROOT_DIR).join(WORKSPACE_DB_PATH);
    let blob_dir = current_dir.join(ROOT_DIR).join(BLOBS_DIR);
    
    match command {
        Command::Branch { name } => { 
            let (_, workspace_db) = update_db(&db_path, &workspace_path).await?;
            branch(name.clone(), &workspace_db).await
        },
        Command::Commit { message } => {
            let (db, workspace_db) = update_db(&db_path, &workspace_path).await?;
            commit(message.clone(), &current_dir, &blob_dir, &db, &workspace_db).await
        },
        Command::CreateWorkspace { repository_url: repo_url, name } => {
             create_workspace(CreateWorkspaceArgs{ repo_url: repo_url.clone(), name: name.clone(), dir: current_dir }).await
        },
        Command::Find(find) => { match find.command {
            FindCommands::Branches => { 
                let (db, workspace_db) = update_db(&db_path, &workspace_path).await?;
                for branch_name in find_branches(&db, &workspace_db)? {
                    println!("\t{}", branch_name);
                }
                Ok(())
            },
            FindCommands::Commits => { 
                let (db, _) = update_db(&db_path, &workspace_path).await?;
                for file_path in find_locks(&db)? {
                    println!("\t{}", file_path);
                }
                Ok(())
            },
        }},
        Command::Lock { file_name } => { 
            let (db, _) = update_db(&db_path, &workspace_path).await?;
            lock(&db, &file_name)
        },
        Command::Login { url, email, password } => {
            login( url, email, password).await
        },
        Command::Logout { url } => {
            logout(url).await
        },
        Command::Merge { branch_name } => { 
            let (db, workspace_db) = update_db(&db_path, &workspace_path).await?;
            merge(branch_name.clone(), &workspace_db).await?;
            Ok(refresh_pending(&db, &workspace_db)?)
        },
        Command::RefreshPending => { 
            let (db, workspace_db) = update_db(&db_path, &workspace_path).await?;
            refresh_pending(&db, &workspace_db)
        },
        Command::Register { url, email, password } => {
            register( RegisterArgs { email: email.clone(), password: password.clone()}, &url).await
        },
        Command::Status => { 
            let (db, workspace_db) = update_db(&db_path, &workspace_path).await?;
            status(&db, &workspace_db)
        },
        Command::Switch { branch_name } => {             
            let (db, workspace_db) = update_db(&db_path, &workspace_path).await?;
            switch(&db, &workspace_db, &branch_name).await
        },
    }
}
