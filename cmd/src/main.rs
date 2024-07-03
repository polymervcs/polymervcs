mod command;
mod find;

use std::env;

use clap::Parser;
use command::Command;
use common::{client::{branch::branch, commit::commit, createworkspace::{create_workspace, CreateWorkspaceArgs}, login::{login, LoginArgs}, merge::merge, register::{register, RegisterArgs}}, db::{self, op::{findbranches::find_branches, findlocks::find_locks, lock::lock}, MODELS}, open, vcerror::VCError, workspace::{self, op::{refreshpending::refresh_pending, status::status, switch::switch}, WORKSPACE_MODELS}};
use find::FindCommands;
use url::Url;

#[tokio::main]
async fn main() -> Result<(), VCError> {
    let cli = command::Cli::parse();

    if let Some(command) = cli.command {
        run_command(&command).await
    } else {
        Err(VCError::CommitError("No Commands Run!".to_owned()))
    }

    //run_command(&Command::CreateWorkspace { name: "testing".to_owned(), repository_url: Url::parse("http://127.0.0.1:3000").unwrap() }).await
}

async fn run_command(command: &Command) -> Result<(), VCError> {
    let current_dir = env::current_dir()?;
    let db_path = current_dir.join("vc.db");
    let workspace_path = current_dir.join("workspace.db");
    let blob_path = current_dir.join("blobs");
    
    match command {
        Command::Branch { name } => { 
            let db = open(&db_path, &MODELS, db::createdefaults::create_defaults)?;
            let workspace_db = open(&workspace_path, &WORKSPACE_MODELS, workspace::createdefaults::create_defaults)?;
            
            branch(name.clone(), Url::parse("http:://example.net").unwrap(), &db, &workspace_db).await
        },
        Command::Commit { message } => {
            let db = open(&db_path, &MODELS, db::createdefaults::create_defaults)?;
            let workspace_db = open(&workspace_path, &WORKSPACE_MODELS, workspace::createdefaults::create_defaults)?;
            
            commit(message.clone(), Url::parse("http:://example.net").unwrap(), &current_dir, &blob_path, &db, &workspace_db).await
        },
        Command::CreateWorkspace { name, repository_url: repo_url } => {
             create_workspace(CreateWorkspaceArgs{ name: name.clone(), repo_url: repo_url.clone(), dir: current_dir }).await
        },
        Command::Find(find) => { match find.command {
            FindCommands::Branches => { 
                let db = open(&db_path, &MODELS, db::createdefaults::create_defaults)?;
                let workspace_db = open(&workspace_path, &WORKSPACE_MODELS, workspace::createdefaults::create_defaults)?;

                for branch_name in find_branches(&db, &workspace_db)? {
                    println!("\t{}", branch_name);
                }
                Ok(())
            },
            FindCommands::Commits => { 
                let db = open(&db_path, &MODELS, db::createdefaults::create_defaults)?;
                let workspace_db = open(&workspace_path, &WORKSPACE_MODELS, workspace::createdefaults::create_defaults)?;
            
                for file_path in find_locks(&db, &workspace_db)? {
                    println!("\t{}", file_path);
                }
                Ok(())
            },
        }},
        Command::Lock { file_name } => { 
            let db = open(&db_path, &MODELS, db::createdefaults::create_defaults)?;
            let workspace_db = open(&workspace_path, &WORKSPACE_MODELS, workspace::createdefaults::create_defaults)?;
            
            lock(&db, &file_name)
        },
        Command::Login { url, email, password } => {
            login(LoginArgs { email: email.clone(), password: password.clone() }, &url).await
        },
        Command::Merge { branch_name } => { 
            let db = open(&db_path, &MODELS, db::createdefaults::create_defaults)?;
            let workspace_db = open(&workspace_path, &WORKSPACE_MODELS, workspace::createdefaults::create_defaults)?;
            
            merge(branch_name.clone(), Url::parse("http:://example.net").unwrap(), &db, &workspace_db).await?;
            Ok(refresh_pending(&db, &workspace_db)?)
        },
        Command::RefreshPending => { 
            let db = open(&db_path, &MODELS, db::createdefaults::create_defaults)?;
            let workspace_db = open(&workspace_path, &WORKSPACE_MODELS, workspace::createdefaults::create_defaults)?;
            
            refresh_pending(&db, &workspace_db)
        },
        Command::Register { url, email, password } => {
            register( RegisterArgs { email: email.clone(), password: password.clone()}, &url).await
        },
        Command::Status => { 
            let db = open(&db_path, &MODELS, db::createdefaults::create_defaults)?;
            let workspace_db = open(&workspace_path, &WORKSPACE_MODELS, workspace::createdefaults::create_defaults)?;
            
            status(&db, &workspace_db)
        },
        Command::Switch { branch_name } => { 
            let db = open(&db_path, &MODELS, db::createdefaults::create_defaults)?;
            let workspace_db = open(&workspace_path, &WORKSPACE_MODELS, workspace::createdefaults::create_defaults)?;
            
            switch(&db, &workspace_db, &branch_name)
        },
    }
}
