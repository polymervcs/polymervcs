mod command;
mod find;

use std::env;

use clap::Parser;
use command::Command;
use common::{client::{branch::branch, commit::commit, createworkspace::create_workspace, findbranches::find_branches_names, findcommits::find_commits, merge::merge, mergeresolve::merge_resolve, signin::signin, signout::signout}, db::{self, user::UserId}, localconfig::localconfig::LocalConfig, open_db, open_workspace_db, pvcserror::PVCSError, workspace::op::{pending::refresh_pending, status::status, switch::switch}, workspace_blobs_dir, workspace_db_path, workspace_workspace_db_path, BLOBS_DIR};
use find::FindCommands;
use relative_path::RelativePathBuf;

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
    let current_dir = RelativePathBuf::from_path(env::current_dir()?)?;
    let db_path = workspace_db_path(&current_dir);
    let workspace_db_path = workspace_workspace_db_path(&current_dir);
    let blobs_dir = workspace_blobs_dir(&current_dir);

    let local_config = LocalConfig::read(&LocalConfig::path())?;

    match command {
        Command::Branch { name } => { 
            branch(&local_config, name.clone(), &db_path, &workspace_db_path, &blobs_dir).await
        },
        Command::Commit { message } => {
            commit(&local_config, message.clone(), &current_dir).await
        },
        Command::CreateWorkspace { repository_url: repo_url, name, email, password } => {
            let session = signin(email, password).await?;
            
            create_workspace(
                &session.access_token,
                &repo_url,
                &UserId::from(session.user.id),
                &name,
                &current_dir,
            ).await
        },
        Command::Find(find) => { match find.command {
            FindCommands::Branches => { 
                for branch_name in find_branches_names(&local_config, &db_path, &workspace_db_path, &blobs_dir).await? {
                    println!("\t{}", branch_name);
                }
                Ok(())
            },
            FindCommands::Commits => { 
                let commits = find_commits(&local_config, &db_path, &workspace_db_path, &blobs_dir).await?;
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
        Command::Signout => {
            let mut local_config = LocalConfig::read(&LocalConfig::path())?;
            signout(&mut local_config).await
        },
        Command::Merge { branch_name } => { 
            merge(&local_config, branch_name, &db_path, &workspace_db_path, &blobs_dir).await
        },
        Command::MergeResolve => {
            merge_resolve(&current_dir, &db_path, &workspace_db_path, &blobs_dir).await
        }
        Command::RefreshPending => { 
            refresh_pending(&local_config.get_active_session_access_token()?, &db_path, &workspace_db_path, &blobs_dir).await
        },
        Command::Signin{ email, password } => {
            let _ = signin(email, password).await?;
            Ok(())
        },
        Command::Status => { 
            let files = status(&local_config, &db_path, &workspace_db_path, &blobs_dir).await?;

            if files.len() > 0 {
                for file in files {
                    println!("\t{}", file);
                }
            } else {
                println!("\nNo changes detected");
            }

            Ok(())            
        },
        Command::Switch { branch_name } => {             
            switch(&local_config, branch_name, &db_path, &workspace_db_path, &blobs_dir).await
        },
    }
}
