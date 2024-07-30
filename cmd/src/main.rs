mod command;
mod find;

use std::env;

use clap::Parser;
use command::Command;
use common::{client::{branch::branch, createworkspace::{create_workspace, CreateWorkspaceArgs}, login::login, logout::logout, register::{register, RegisterArgs}}, pvcserror::PVCSError, workspace::op::refreshpending::refresh_pending, BLOBS_DIR, DB_PATH, ROOT_DIR, WORKSPACE_DB_PATH};
use find::FindCommands;

#[tokio::main]
async fn main() -> Result<(), PVCSError> {
    let cli = command::Cli::parse();

    if let Some(command) = cli.command {
        run_command(&command).await
    } else {
        Err(PVCSError::CommandError("No commands specified".to_owned()))
    }
}

async fn run_command(command: &Command) -> Result<(), PVCSError> {
    let current_dir = env::current_dir()?;
    let db_path = current_dir.join(ROOT_DIR).join(DB_PATH);
    let workspace_path = current_dir.join(ROOT_DIR).join(WORKSPACE_DB_PATH);
    let blobs_dir = current_dir.join(ROOT_DIR).join(BLOBS_DIR);
    
    match command {
        Command::Branch { name } => { 
            branch(name.clone(), &db_path, &workspace_path, &blobs_dir).await
        },
        Command::Commit { message: _ } => {
            //commit(message.clone(), &current_dir, &blobs_dir, &db, &workspace_db).await
            Ok(())
        },
        Command::CreateWorkspace { repository_url: repo_url, name } => {
            create_workspace(CreateWorkspaceArgs{ repo_url: repo_url.clone(), name: name.clone(), dir: current_dir }).await
        },
        Command::Find(find) => { match find.command {
            FindCommands::Branches => { 
                // let (db, workspace_db) = update_db(&db_path, &workspace_path, &blobs_dir).await?;
                // for branch_name in find_branches(&db, &workspace_db)? {
                //     println!("\t{}", branch_name);
                // }
                Ok(())
            },
            FindCommands::Commits => { 
                // let (db, _) = update_db(&db_path, &workspace_path, &blobs_dir).await?;
                // for file_path in find_locks(&db)? {
                //     println!("\t{}", file_path);
                // }
                Ok(())
            },
        }},
        Command::Lock { file_name: _ } => { 
            // let (db, _) = update_db(&db_path, &workspace_path, &blobs_dir).await?;
            // lock(&db, &file_name)
            Ok(())
        },
        Command::Login { url, email, password } => {
            login( url, email, password).await
        },
        Command::Logout { url } => {
            logout(url).await
        },
        Command::Merge { branch_name: _ } => { 
            // let (db, workspace_db) = update_db(&db_path, &workspace_path, &blobs_dir).await?;
            // merge(branch_name.clone(), &workspace_db).await?;
            // Ok(refresh_pending(&db, &workspace_db)?)
            Ok(())
        },
        Command::RefreshPending => { 
            refresh_pending(&db_path, &workspace_path, &blobs_dir).await
        },
        Command::Register { url, email, password } => {
            register( RegisterArgs { email: email.clone(), password: password.clone()}, &url).await
        },
        Command::Status => { 
            // let (db, workspace_db) = update_db(&db_path, &workspace_path, &blobs_dir).await?;
            // status(&db, &workspace_db)
            Ok(())
        },
        Command::Switch { branch_name: _ } => {             
            // let (db, workspace_db) = update_db(&db_path, &workspace_path, &blobs_dir).await?;
            // switch(&db, &workspace_db, &branch_name).await
            Ok(())
        },
    }
}
