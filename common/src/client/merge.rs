use std::path::PathBuf;

use crate::{db::{self, onetomany::branchparents::Parent}, get_workspace, localconfig::localconfig::LocalConfig, open_workspace_db, pvcserror::PVCSError, workspace::{activemerge::ActiveMerge, op::shouldupdatedb::open_and_update_db, workspace::{Workspace, WorkspaceId}}};

pub async fn merge<'a>(local_config: &LocalConfig, from_branch_name: &String, workspace_dir: &PathBuf) -> Result<(), PVCSError> {
    let mut workspace_db = open_workspace_db(workspace_dir).await?;
    let workspace = get_workspace(&mut workspace_db).await?;
    if workspace.active_merge.is_some() {
        return Err(PVCSError::MergeError("Merge already in progress".to_owned()));
    };

    let bearer_token = local_config.get_session_access_token(&workspace.user_id)?;
    let mut db = open_and_update_db(&workspace.repository_url, &bearer_token, workspace_dir).await?;

    let Parent::Commit(latest_workspace_commit_id) = &workspace.working_parent.0 else {
        return Err(PVCSError::MergeError("Branch does not exist".to_owned()));
    };
    let latest_workspace_commit_id = *latest_workspace_commit_id;

    // TODO: support merging from arbitrary commits
    let conflicts = db::op::merge::merge(&mut db, &latest_workspace_commit_id, &from_branch_name).await?;

    Workspace::update_by_workspace_id(WorkspaceId::default())
        .active_merge(toasty::Json(Some(ActiveMerge {
            commit_id: latest_workspace_commit_id,
            conflicts: toasty::Json(conflicts),
        })))
        .exec(&mut workspace_db)
        .await?;

    Ok(())
}
