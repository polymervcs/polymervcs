use std::path::PathBuf;

use native_db::Builder;

use crate::{db::{self, op::get_latest_commit, MODELS}, localconfig::cookiestore::cookie_store, pvcserror::PVCSError, workspace::{activemerge::ActiveMerge, manytomany::workingancestries::WorkingAncestries, op::{downloaddb::download_db, shouldupdatedb::should_update_db}, workspace::{Workspace, WorkspaceId}, WORKSPACE_MODELS}};

pub async fn merge(from_branch_name: &String, db_path: &PathBuf, workspace_db_path: &PathBuf, blobs_dir: &PathBuf) -> Result<(), PVCSError> {
    let workspace_db = Builder::new().open(&WORKSPACE_MODELS, workspace_db_path)?;
    let workspace_r = workspace_db.r_transaction()?;

    if workspace_r.scan().primary::<WorkingAncestries>()?.all().count() > 1 {
        return Err(PVCSError::MergeError("Workspace appears to have pending changes".to_owned()));
    };

    let Some(workspace) = workspace_r.get().primary::<Workspace>(WorkspaceId::default())? else {
        return Err(PVCSError::MergeError("Active workspace does not exist".to_owned()));
    };

    if workspace.active_merge.is_some() {
        return Err(PVCSError::MergeError("Merge already in progress".to_owned()));
    };
    
    let client = reqwest::Client::builder()
        .cookie_provider(cookie_store())
        .build()?;

    let db = if should_update_db(&workspace_db, &db_path).await? {
        download_db(&client, &workspace.repository_url, &db_path, &blobs_dir).await?
    } else {
        Builder::new().open(&MODELS, &db_path)?
    };

    let r = db.r_transaction()?;

    let Some(latest_workspace_commit) = get_latest_commit(&r, &workspace.working_branch_id)? else {
        return Err(PVCSError::MergeError("Branch does not exist".to_owned()));
    };

    // TODO: support merging from arbitrary commits
    let conflicts = db::op::merge::merge(&r, &latest_workspace_commit.commit_id, &from_branch_name)?;

    let mut new_workspace = workspace.clone();
    new_workspace.active_merge = Some(ActiveMerge {
        commit_id: latest_workspace_commit.commit_id,
        conflicts 
    });
    let workspace_rw = workspace_db.rw_transaction()?;
    workspace_rw.update(workspace, new_workspace)?;
    workspace_rw.commit()?;

    Ok(())
}