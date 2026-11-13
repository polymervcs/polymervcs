mod command;
mod find;

use std::path::PathBuf;

use clap::Parser;
use command::Command;
use common::{auth::validation::{email::Email, password::Password, serverurl::ServerUrl}, client::{branch::branch_from_working_parent, commit::commit, findbranches::find_branches, findcommits::find_commits, merge::merge_from_branch, mergeresolve::merge_resolve, signin::signin, signout::signout_from_workspace, workspace::create_workspace}, check_for_update, current_dir, localconfig::localconfig::LocalConfig, workspace::op::{pending::refresh_pending, status::status, switch::switch}};
use find::FindCommands;
use validator::Validate;

#[tokio::main]
async fn main() -> Result<(), anyhow::Error> {
    let subscriber = tracing_subscriber::FmtSubscriber::new();
    tracing::subscriber::set_global_default(subscriber).expect("Could not create global tracing subscriber");

    let current_dir = current_dir()?;
    let cli = command::Cli::parse();

    if let Some(command) = cli.command {
        run_command(command, current_dir).await
    } else {
        Err(anyhow::anyhow!("No commands specified"))
    }
}

async fn run_command(command: Command, current_dir: PathBuf) -> Result<(), anyhow::Error> {
    match command {
        Command::Branch { name } => { 
            branch_from_working_parent(&name, &current_dir).await
        },
        Command::Commit { message } => {
            commit(&message, &current_dir).await.map(|_| ())
        },
        Command::CreateWorkspace { server_url, name } => {
            let server_url = ServerUrl { server_url };
            if server_url.validate().is_err() {
                return Err(anyhow::anyhow!("Server URL is invalid"))
            };
            create_workspace(&server_url, &name, &current_dir,).await
        },
        Command::Find(find) => { match find.command {
            FindCommands::Branches => {
                let branches = find_branches(&current_dir).await?;
                let mut db = common::open_db(&current_dir).await?;
                for branch in branches {
                    println!("\t{}", branch.branch_id.get_full_branch_name(&mut db).await?);
                }
                Ok(())
            },
            FindCommands::Commits => {
                let commits = find_commits(&current_dir).await?;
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
            signout_from_workspace(&current_dir).await
        },
        Command::MergeFromBranch { branch_name } => {
            merge_from_branch(&branch_name, &current_dir).await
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
                return Err(anyhow::anyhow!("Server URL is invalid"))
            };

            let email = Email { email };
            if email.validate().is_err() {
                return Err(anyhow::anyhow!("Email is invalid"))
            };

            let password = Password { password };
            if password.validate().is_err() {
                return Err(anyhow::anyhow!("Password is invalid"))
            };

            tracing::info!("siging in");
            let login_session = signin(&server_url, &email, &password).await?;

            let mut local_config = LocalConfig::read(&LocalConfig::path())?;
            local_config.sessions.insert(server_url, login_session);
            local_config.write(&LocalConfig::path())?;

            Ok(())
        },
        Command::Status => { 
            let files = status(&current_dir).await?;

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
            switch( &branch_name, &current_dir).await
        },
        Command::Update => {
            match check_for_update().await? {
                Some(latest) => println!("A new version of pvcs is available: {latest} (current version: {})", env!("CARGO_PKG_VERSION")),
                None => println!("pvcs {} is the latest version", env!("CARGO_PKG_VERSION")),
            }
            Ok(())
        },
    }
}
