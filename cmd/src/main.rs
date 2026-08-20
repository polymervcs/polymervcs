mod command;
mod find;

use clap::Parser;
use command::Command;
use common::{auth::{validation::{email::Email, password::Password, serverurl::ServerUrl}, wire::signin::Signin}, client::{branch::branch, commit::commit, createworkspace::create_workspace, findbranches::find_branches, findcommits::find_commits, merge::merge, mergeresolve::merge_resolve, signin::signin, signout::signout}, current_dir, localconfig::localconfig::{LocalConfig, SignInState}, pvcserror::PVCSError, workspace::op::{pending::refresh_pending, status::status, switch::switch}};
use find::FindCommands;
use validator::Validate;

#[tokio::main]
async fn main() -> Result<(), PVCSError> {
    let cli = command::Cli::parse();

    if let Some(command) = cli.command {
        run_command(command).await
    } else {
        Err(PVCSError::CommandError("No commands specified".to_owned()))
    }
}

async fn run_command(command: Command) -> Result<(), PVCSError> {
    let current_dir = current_dir()?;
    let local_config = LocalConfig::read(&LocalConfig::path())?;

    match command {
        Command::Branch { name } => { 
            branch(&local_config, name.clone(), &current_dir).await
        },
        Command::Commit { message } => {
            commit(&local_config, message.clone(), &current_dir).await
                .map(|_| ())
        },
        Command::CreateWorkspace { server_url: repo_url, name } => {
            let user_id = local_config.get_active_user_id()
                .ok_or_else(|| PVCSError::CommandError("You do not appear to be logged in".to_owned()))?;
            let bearer_token = local_config.get_active_session_access_token()?;

            create_workspace(
                &bearer_token,
                &repo_url,
                &user_id,
                &name,
                &current_dir,
            ).await
        },
        Command::Find(find) => { match find.command {
            FindCommands::Branches => {
                let branches = find_branches(&local_config, &current_dir).await?;
                let mut db = common::open_db(&current_dir).await?;
                for branch in branches {
                    println!("\t{}", branch.branch_id.get_full_branch_name(&mut db).await?);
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
            todo!()
        },
        Command::Signout => {
            let mut local_config = LocalConfig::read(&LocalConfig::path())?;
            signout(&mut local_config).await
        },
        Command::Merge { branch_name } => {
            merge(&local_config, &branch_name, &current_dir).await
        },
        Command::MergeResolve => {
            merge_resolve(&current_dir).await
        }
        Command::RefreshPending => {
            refresh_pending(&current_dir).await
        },
        Command::Signin{ server_url, email, password } => {
            let server_url = ServerUrl { server_url };
            if server_url.validate().is_err() {
                return Err(PVCSError::CommandError("Server URL is invalid".to_owned()))
            };

            let email = Email { email };
            if email.validate().is_err() {
                return Err(PVCSError::CommandError("Email is invalid".to_owned()))
            };

            let password = Password { password };
            if password.validate().is_err() {
                return Err(PVCSError::CommandError("Password is invalid".to_owned()))
            };

            let session = signin(&server_url, &Signin::new(email, password)).await?;

            let mut local_config = LocalConfig::read(&LocalConfig::path())?;
            local_config.sign_in_state = Some(SignInState::SignedIn(session.user.id.clone(), None));
            local_config.write(&LocalConfig::path())?;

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
            switch(&local_config, &branch_name, &current_dir).await
        },
    }
}
