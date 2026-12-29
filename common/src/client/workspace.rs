use std::path::{Path, PathBuf};

use anyhow::Context;
use dioxus::prelude::*;
use tokio::task::JoinSet;

use crate::{auth::{loginsession::LoginSession, validation::serverurl::ServerUrl}, client::{refresh::ensure_fresh_session, syncdb::sync_db}, db::{commit::Commit, manytomany::ancestry::Ancestry, onetomany::branchparents::Parent}, get_workspace, new_workspace, open_db, open_workspace_db, paths::{blobs_dir, db_dir, db_path, hide_root_dir, workspace_absolute_path, workspace_db_path, write_file_entry}};

pub async fn create_workspace(server_url: &ServerUrl, name: &String, root_: &Path,) -> Result<(), anyhow::Error> {
    let login_session = ensure_fresh_session(server_url).await?;

    let workspace_dir = root_.join(name);
    if db_path(&workspace_dir).try_exists()? {
        return Err(anyhow::anyhow!("A version control repo already seems to exist at {}", name));
    }
    if workspace_db_path(&workspace_dir).try_exists()? {
        return Err(anyhow::anyhow!("A version control repo already seems to exist at {}", name));
    }

    // Only in a new or empty folder, so no file of the person's is written over
    let workspace_dir_existed = workspace_dir.try_exists()?;
    if workspace_dir_existed && std::fs::read_dir(&workspace_dir)?.next().is_some() {
        return Err(anyhow::anyhow!("{} isn't empty: a workspace can only be created in a new or empty folder", name));
    }

    // Everything made from here on is deleted if something fails, leaving the folder as it was, so trying again isn't
    // refused as a workspace already there
    let result = make_workspace(server_url, &login_session, &workspace_dir).await;
    if result.is_err() {
        let cleanup = match workspace_dir_existed {
            true => remove_contents(&workspace_dir),
            false => std::fs::remove_dir_all(&workspace_dir),
        };
        if let Err(err) = cleanup {
            warn!("Couldn't delete what was made in {} after failing to create the workspace: {err}", workspace_dir.display());
        }
    }
    result
}

/// Deletes everything in `dir`, keeping `dir`.
fn remove_contents(dir: &Path) -> std::io::Result<()> {
    for entry in std::fs::read_dir(dir)? {
        let entry = entry?;
        match entry.file_type()?.is_dir() {
            true => std::fs::remove_dir_all(entry.path())?,
            false => std::fs::remove_file(entry.path())?,
        }
    }
    Ok(())
}

async fn make_workspace(server_url: &ServerUrl, login_session: &LoginSession, workspace_dir: &Path) -> Result<(), anyhow::Error> {
    tokio::fs::create_dir_all(db_dir(workspace_dir)).await?;
    hide_root_dir(workspace_dir);

    info!("Syncing Db");
    sync_db(server_url, &login_session.access_token, workspace_dir).await?;
    info!("Sync Db Complete");

    info!("Creating Workspace");
    // Its folder's name, until it's renamed
    let name = workspace_dir.file_name().map_or_else(|| workspace_dir.display().to_string(), |name| name.to_string_lossy().into_owned());
    new_workspace(workspace_dir, &name, &login_session.user.id, server_url).await?;
    info!("Creating Workspace Complete");

    info!("Building Workspace");
    let mut workspace_db = open_workspace_db(workspace_dir).await?;
    let working_parent = get_workspace(&mut workspace_db).await?.working_parent;
    build_workspace(workspace_dir.to_path_buf(), &working_parent).await?;
    debug!("Building Workspace Complete");

    Ok(())
}

async fn build_workspace(workspace_dir: PathBuf, working_parent: &Parent) -> Result<(), anyhow::Error> {
    let mut db = open_db(&workspace_dir).await?;

    match working_parent {
        Parent::Branch(branch_id) => {
            if let Some(parent_commit) = branch_id.get_parent_commit(&mut db).await? {
                build_workspace_files(&workspace_dir, &parent_commit, &mut db).await?;
            }
        },
        Parent::Commit(commit_id) => {
            let commit = Commit::filter_by_commit_id(commit_id).first().exec(&mut db).await?
                .ok_or_else(|| anyhow::anyhow!("Commit {} not found", commit_id.0))?;
            build_workspace_files(&workspace_dir, &commit, &mut db).await?;
        },
    };

    Ok(())
}

async fn build_workspace_files(workspace_dir: &Path, commit: &Commit, db: &mut dyn toasty::Executor) -> Result<(), anyhow::Error> {
    let mut ancestries = vec![];
    Ancestry::get_decendents(db, &commit.root_file_id, &mut ancestries).await?;

    let mut join_set = JoinSet::new();
    for ancestry in ancestries {
        let committed_file = ancestry.committed_file().exec(db).await?;
        let path = workspace_absolute_path(workspace_dir, &committed_file.path);
        let blobs_dir = blobs_dir(workspace_dir);
        join_set.spawn(async move {
            write_file_entry(path.clone(), blobs_dir, committed_file.entry.0).await
                .with_context(|| format!("Couldn't write {}", path.display()))
        });
    }
    // Every write finishes before an error is returned, so none is left running
    join_set.join_all().await.into_iter().collect()
}
