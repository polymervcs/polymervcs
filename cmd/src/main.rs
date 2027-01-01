#![allow(clippy::print_stdout, reason = "printing is how a command-line tool answers")]

mod command;
mod find;
mod signininput;

use std::path::{Component, Path, PathBuf};

use anyhow::Context;
use clap::Parser;
use command::Command;
use common::{auth::validation::{email::Email, password::Password, serverurl::ServerUrl}, check_for_update, client::{bearertoken::use_service_token, branch::{branch_from_working_parent, delete_branch_name, rename_branch_name}, commit::commit, findbranches::find_branches, findcommits::find_commits, findusers::find_user_names, lock::{find_locks, find_locks_for_paths, lock_files, release_locks}, merge::merge_from_branch, mergeresolve::merge_resolve, sessionstore::{KeyringLocked, save_session}, signin::signin, signout::signout_from_workspace, switch::{switch, switch_to_branch_name}, workspace::create_workspace}, db::{commit::CommitId, lock::{LockDisplayData, LockType}, onetomany::branchparents::Parent}, get_workspace, open_workspace_db, paths::{RepoPath, current_dir}, workspace::op::{pending::refresh_pending, renameworkspace::rename_workspace, status::status}};
use find::FindCommands;

const TOKEN_ENV: &str = "PVCS_TOKEN";

#[tokio::main]
async fn main() -> Result<(), anyhow::Error> {
    common::install_crypto_provider();
    let subscriber = tracing_subscriber::FmtSubscriber::builder().with_target(false).finish();
    tracing::subscriber::set_global_default(subscriber)?;

    let current_dir = current_dir()?;
    let cli = command::Cli::parse();

    let Some(command) = cli.command else {
        return Err(anyhow::anyhow!("No commands specified"));
    };
    // An empty variable is usually a CI secret that didn't expand, so it counts as unset
    if let Some(token) = std::env::var(TOKEN_ENV).ok().filter(|token| !token.trim().is_empty()) {
        use_service_token(&token).with_context(|| format!("Couldn't use {TOKEN_ENV}"))?;
    }
    match run_command(command, current_dir).await {
        // Only the request to unlock, without the error's usual "Error:" and debug formatting
        Err(err) if KeyringLocked::caused(&err) => {
            eprintln!("{KeyringLocked}");
            std::process::exit(1);
        },
        result => result,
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
            let server_url = ServerUrl::try_new(server_url)?;
            create_workspace(&server_url, &name, &current_dir,).await
        },
        Command::DeleteBranch { branch_name } => {
            delete_branch_name(&branch_name, &current_dir).await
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
        Command::Lock { paths } => {
            let paths = workspace_paths(&current_dir, paths)?;
            lock_files(&current_dir, paths).await.map(|_| ())
        },
        Command::Locks { all, mine } => {
            let workspace = get_workspace(&mut open_workspace_db(&current_dir).await?).await?;
            let locks = find_locks(&current_dir).await?;
            let user_names = find_user_names(&current_dir).await.unwrap_or_default();

            let mut shown = 0;
            for LockDisplayData { lock, destination_full_branch_name, holder_full_branch_name } in locks {
                if !all && lock.lock_type != LockType::Locked { continue; }
                if mine && lock.user_id != workspace.user_id { continue; }
                let status = match lock.lock_type {
                    LockType::Locked => "Locked",
                    LockType::Retained => "Retained",
                };
                let user = user_names.get(&lock.user_id).cloned().unwrap_or_else(|| lock.user_id.0.to_string());
                // Which of your own workspaces has it. Other people's mean nothing here
                let workspace_note = match (lock.workspace_id == workspace.workspace_id, lock.user_id == workspace.user_id) {
                    (true, _) => " (this workspace)",
                    (false, true) => " (another workspace)",
                    (false, false) => "",
                };
                println!("\t{status}\t{}\ttoward {destination_full_branch_name}\ton {holder_full_branch_name}\t{user}{workspace_note}\t{:.0}", lock.file_path, lock.creation_time);
                shown += 1;
            }
            if shown == 0 {
                println!("\nNo file locks");
            }

            Ok(())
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
        Command::RenameBranch { branch_name, new_name } => {
            rename_branch_name(&branch_name, &new_name, &current_dir).await
        },
        Command::RenameWorkspace { new_name } => {
            rename_workspace(&current_dir, &new_name).await
        },
        Command::Signin => {
            // Each is checked before the next is asked for, so a typo doesn't cost a password
            let server_url = signininput::ask(&signininput::SERVER_URL, |server_url| Ok(ServerUrl::try_new(server_url)?))?;

            let email = signininput::ask(&signininput::EMAIL, |email| {
                Email::new(&email).map_err(|_| anyhow::anyhow!("Email is invalid"))
            })?;

            let password = signininput::ask(&signininput::PASSWORD, |password| {
                Password::new(&password).map_err(|_| anyhow::anyhow!("Password is invalid"))
            })?;

            tracing::info!("signing in");
            let login_session = signin(&server_url, &email, &password).await?;

            save_session(&server_url, &login_session).await
        },
        Command::Signout => {
            signout_from_workspace(&current_dir).await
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
        Command::Switch { branch_name, commit } => {
            refresh_pending(&current_dir).await?;
            match (branch_name, commit) {
                (_, Some(commit_id)) => switch(&Parent::Commit(CommitId(commit_id)), &current_dir).await,
                (Some(branch_name), None) => switch_to_branch_name(&branch_name, &current_dir).await,
                (None, None) => Err(anyhow::anyhow!("Name a branch or a commit to switch to")),
            }
        },
        Command::Unlock { paths, remove } => {
            let paths = workspace_paths(&current_dir, paths)?;
            let lock_ids = find_locks_for_paths(&current_dir, paths).await?.into_iter().map(|lock| lock.lock_id).collect();
            release_locks(&current_dir, lock_ids, remove).await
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

fn workspace_paths(workspace_dir: &Path, paths: Vec<String>) -> Result<Vec<RepoPath>, anyhow::Error> {
    paths.into_iter()
        .map(|path| {
            let mut absolute_path = PathBuf::new();
            for component in workspace_dir.join(&path).components() {
                match component {
                    Component::CurDir => {},
                    Component::ParentDir => { absolute_path.pop(); },
                    component => absolute_path.push(component),
                }
            }
            match absolute_path.strip_prefix(workspace_dir) {
                Ok(relative_path) if !relative_path.as_os_str().is_empty() => RepoPath::from_relative(relative_path),
                _ => Err(anyhow::anyhow!("{path} isn't in the workspace")),
            }
        })
        .collect()
}
