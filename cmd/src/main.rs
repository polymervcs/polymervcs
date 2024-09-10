mod command;
mod find;

use std::env;

use clap::Parser;
use command::Command;
use common::{client::{branch::branch, commit::commit, createworkspace::{create_workspace, CreateWorkspaceArgs}, findbranches::find_branches, findcommits::find_commits, signin::signin, logout::logout, merge::merge, mergeresolve::merge_resolve, register::{register, RegisterArgs}}, pvcserror::PVCSError, workspace::op::{refreshpending::refresh_pending, status::status, switch::switch}, BLOBS_DIR, DB_PATH, ROOT_DIR, WORKSPACE_DB_PATH};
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
        Command::Commit { message } => {
            commit(message.clone(), &current_dir, &db_path, &workspace_path, &blobs_dir).await
        },
        Command::CreateWorkspace { repository_url: repo_url, name } => {
            create_workspace(CreateWorkspaceArgs{ repo_url: repo_url.clone(), name: name.clone(), dir: current_dir }).await
        },
        Command::Find(find) => { match find.command {
            FindCommands::Branches => { 
                let branches = find_branches(&db_path, &workspace_path, &blobs_dir).await?;
                for branch_name in branches {
                    println!("\t{}", branch_name);
                }
                Ok(())
            },
            FindCommands::Commits => { 
                let commits = find_commits(&db_path, &workspace_path, &blobs_dir).await?;
                for commit in commits {
                    println!("\t{}", commit);
                }
                Ok(())
            },
        }},
        Command::Lock { file_name: _ } => { 
            // let (db, _) = update_db(&db_path, &workspace_path, &blobs_dir).await?;
            // lock(&db, &file_name)
            Ok(())
        },
        Command::Signin { url, email, password } => {
            signin( url, email, password).await
        },
        Command::Logout { url } => {
            logout(url).await
        },
        Command::Merge { branch_name } => { 
            merge(branch_name, &db_path, &workspace_path, &blobs_dir).await
        },
        Command::MergeResolve => {
            merge_resolve(&current_dir, &db_path, &workspace_path, &blobs_dir).await
        }
        Command::RefreshPending => { 
            refresh_pending(&db_path, &workspace_path, &blobs_dir).await
        },
        Command::Register { url, email, password } => {
            register( RegisterArgs { email: email.clone(), password: password.clone()}, &url).await
        },
        Command::Status => { 
            status(&db_path, &workspace_path, &blobs_dir).await
        },
        Command::Switch { branch_name } => {             
            switch(branch_name, &db_path, &workspace_path, &blobs_dir).await
        },
    }
}
