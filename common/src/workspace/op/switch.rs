use std::path::PathBuf;

use native_db::Builder;

use crate::{db::{datetime::DateTime, onetomany::branchparents::Parent, op::{get_branch, get_latest_commit, get_parent_branch}, MODELS}, localconfig::localconfig::LocalConfig, pvcserror::PVCSError, workspace::{workspace::{Workspace, WorkspaceId}, WORKSPACE_MODELS}};

use super::{downloaddb::download_db, reset::reset_working_ancestries, shouldupdatedb::should_update_db};

pub async fn switch<'a>(local_config: &LocalConfig, branch_name: &String, db_path: &PathBuf, workspace_db_path: &PathBuf, blobs_dir: &PathBuf) -> Result<(), PVCSError>{
    let workspace_db = Builder::new().open(&WORKSPACE_MODELS, workspace_db_path)?;            
    let workspace_r = workspace_db.r_transaction()?;
    let Some(workspace) = workspace_r.get().primary::<Workspace>(WorkspaceId::default())? else {
        return Err(PVCSError::CommitError("Active workspace does not exist".to_owned()));
    };
    
    let bearer_token = local_config.get_session_access_token(&workspace.repository)?;
    let server_url = &workspace.repository.get_server_url(&bearer_token).await?;

    let db = if should_update_db(&server_url, &bearer_token, &workspace_db, &db_path).await? {
        download_db(&server_url, &bearer_token, &db_path, &blobs_dir).await?
    } else {
        Builder::new().open(&MODELS, db_path)?
    };
    let db_r = db.r_transaction()?;

    let Some(switch_branch) = get_branch(&db_r, &branch_name)? else {
        return Err(PVCSError::SwitchError(format!("Branch {} not found", &branch_name)));
    };

    let parent = match get_latest_commit(&db_r, &switch_branch.branch_id)? {
        Some(latest_commit) => Some(Parent::Commit(latest_commit.commit_id)),
        None => match get_parent_branch(&db_r, &switch_branch)? {
            Some(parent_branch) => Some(Parent::Branch(parent_branch.branch_id)),
            None => None,
        }
    };

    let mut new_workspace = workspace.clone();
    new_workspace.working_parent = parent;
    new_workspace.working_branch_id = switch_branch.branch_id;

    let rw = workspace_db.rw_transaction()?;
    rw.update(workspace, new_workspace)?;
    reset_working_ancestries(&rw, &DateTime(chrono::Utc::now()))?;
    rw.commit()?;

    Ok(())
}
