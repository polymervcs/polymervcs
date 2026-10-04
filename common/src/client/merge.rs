use std::path::PathBuf;

use crate::{client::refresh::ensure_fresh_session, db::{self, onetomany::branchparents::Parent}, get_workspace, localconfig::localconfig::LocalConfig, open_workspace_db, workspace::{activemerge::ActiveMerge, op::shouldupdatedb::open_and_update_db, workspace::{Workspace, WorkspaceId}}};

pub async fn merge<'a>(from_branch_name: &String, workspace_dir: &PathBuf) -> Result<(), anyhow::Error> {
    let mut workspace_db = open_workspace_db(workspace_dir).await?;
    let workspace = get_workspace(&mut workspace_db).await?;
    if workspace.active_merge.is_some() {
        return Err(anyhow::anyhow!("Merge already in progress"));
    };
    let mut local_config = LocalConfig::read(&LocalConfig::path())?;
    let login_session = ensure_fresh_session(&mut local_config, &workspace.server_url).await?;
    let mut db = open_and_update_db(&workspace.server_url, &login_session.access_token, workspace_dir).await?;

    let Parent::Commit(latest_workspace_commit_id) = &workspace.working_parent else {
        return Err(anyhow::anyhow!("Branch does not exist"));
    };
    let latest_workspace_commit_id = *latest_workspace_commit_id;

    // TODO: support merging from arbitrary commits
    let (from_branch_id, conflicts) = db::op::merge::merge(&mut db, &latest_workspace_commit_id, &from_branch_name).await?;

    Workspace::update_by_workspace_id(WorkspaceId::default())
        .active_merge(toasty::Json(Some(ActiveMerge {
            commit_id: latest_workspace_commit_id,
            from_branch_id,
            conflicts: toasty::Json(conflicts),
        })))
        .exec(&mut workspace_db)
        .await?;

    Ok(())
}

pub async fn cancel_merge(workspace_dir: &PathBuf) -> Result<(), anyhow::Error> {
    let mut workspace_db = open_workspace_db(workspace_dir).await?;
    let workspace = get_workspace(&mut workspace_db).await?;
    if workspace.active_merge.is_none() {
        return Err(anyhow::anyhow!("No active merge"));
    };

    Workspace::update_by_workspace_id(WorkspaceId::default())
        .active_merge(Option::None)
        .exec(&mut workspace_db)
        .await?;

    Ok(())
}
