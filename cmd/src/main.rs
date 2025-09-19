mod command;
mod find;

use clap::Parser;
use command::Command;
use common::{client::{branch::branch, commit::commit, createworkspace::create_workspace, findbranches::find_branches_names, findcommits::find_commits, merge::merge, mergeresolve::merge_resolve, signin::signin, signout::signout}, current_dir, db::user::UserId, localconfig::localconfig::LocalConfig, pvcserror::PVCSError, workspace::op::{status::status, switch::switch}};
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
    let current_dir = current_dir()?;
    let local_config = LocalConfig::read(&LocalConfig::path())?;

    match command {
        Command::Branch { name } => { 
            branch(&local_config, name.clone(), &current_dir).await
        },
        Command::Commit { message } => {
            commit(&local_config, message.clone(), &current_dir).await
                .and_then(|_| Ok(()))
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
                for branch_name in find_branches_names(&local_config, &current_dir).await? {
                    println!("\t{}", branch_name);
                }
                Ok(())
            },
            FindCommands::Commits => { 
                let commits = find_commits(&local_config, &current_dir).await?;
                for commit in commits {
                    println!("\t{}/{}", commit.commit_id.0.to_string(), commit.message);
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
            merge(&local_config, branch_name, &current_dir).await
        },
        Command::MergeResolve => {
            merge_resolve(&current_dir).await
        }
        Command::RefreshPending => { 
            //refresh_pending(&local_config.get_active_session_access_token()?, &current_dir).await
            Ok(())
        },
        Command::Signin{ email, password } => {
            let _ = signin(email, password).await?;
            Ok(())
        },
        Command::Status => { 
            let files = status(&local_config,&current_dir).await?;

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
            switch(&local_config, branch_name, &current_dir).await
        },
    }
}
