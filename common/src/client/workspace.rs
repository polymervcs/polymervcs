use std::path::PathBuf;

use dioxus::prelude::*;
use tokio::task::JoinSet;

use crate::{auth::validation::serverurl::ServerUrl, blobs_dir, client::syncdb::sync_db, db::{commit::Commit, manytomany::ancestry::Ancestry, onetomany::branchparents::Parent}, db_path, get_workspace, localconfig::localconfig::LocalConfig, new_workspace, open_db, open_workspace_db, pvcserror::PVCSError, workspace_absolute_path, workspace_db_path, write_file_entry};

pub async fn create_workspace(server_url: &ServerUrl, name: &String, root_: &PathBuf,) -> Result<(), PVCSError> {
    pub async fn build_workspace(workspace_dir: PathBuf, working_parent: &Parent) -> Result<(), PVCSError> {
        let mut db = open_db(&workspace_dir).await?;

        match working_parent {
            Parent::Branch(branch_id) => {
                if let Some(parent_commit) = branch_id.get_parent_commit(&mut db).await? {
                    build_workspace_files(&workspace_dir, &parent_commit, &mut db).await?;
                }
            },
            Parent::Commit(commit_id) => {
                let commit = Commit::filter_by_commit_id(commit_id).first().exec(&mut db).await?.unwrap();
                build_workspace_files(&workspace_dir, &commit, &mut db).await?;
            },
        };

        Ok(())
    }

    async fn build_workspace_files(workspace_dir: &PathBuf, commit: &Commit, db: &mut dyn toasty::Executor) -> Result<(), PVCSError> {
        let mut ancestries = vec![];
        Ancestry::get_decendents(db, &commit.root_file_id, &mut ancestries, true).await?;

        let mut join_set = JoinSet::new();
        for ancestry in ancestries {
            let committed_file = ancestry.committed_file().exec(db).await?;
            let path = ancestry.file_path().exec(db).await?;
            join_set.spawn(
                write_file_entry(
                    workspace_absolute_path(&workspace_dir.clone(), &path.file_path),
                    blobs_dir(&workspace_dir),
                    committed_file.entry.0
                )
            );
        }
        join_set.join_all().await;

        Ok(())
    }
    
    let local_config = LocalConfig::read(&LocalConfig::path())?;
    let Some(login_session) = local_config.sessions.get(&server_url) else {
        return Err(PVCSError::CommandError(format!("You are not signed in to {}", server_url.server_url)));
    };
    
    let workspace_dir = root_.join(name);
    if db_path(&workspace_dir).try_exists()? {
        return Err(PVCSError::CommitError(format!("A version control repo already seems to exist at {}", name)));
    }
    if workspace_db_path(&workspace_dir).try_exists()? {
        return Err(PVCSError::CommitError(format!("A version control repo already seems to exist at {}", name)));
    }

    tokio::fs::create_dir_all(db_path(&workspace_dir).parent().unwrap()).await?;

    #[cfg(not(unix))]
    {
        info!("Hiding Workspace");
        hf::hide(root_dir(&workspace_dir))?;
    }

    info!("Syncing Db");
    sync_db(server_url, &login_session.access_token, &workspace_dir).await?;
    info!("Sync Db Complete");

    info!("Creating Workspace");
    new_workspace(&workspace_dir, &login_session.user.id, server_url).await?;
    info!("Creating Workspace Complete");

    info!("Building Workspace");
    let mut workspace_db = open_workspace_db(&workspace_dir).await?;
    let working_parent = get_workspace(&mut workspace_db).await?.working_parent.0;
    build_workspace(workspace_dir, &working_parent).await?;
    debug!("Building Workspace Complete");

    Ok(())
}
