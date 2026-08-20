use std::path::PathBuf;

use crate::{db::{branch::Branch, onetomany::branchparents::Parent}, get_workspace, localconfig::localconfig::LocalConfig, open_workspace_db, pvcserror::PVCSError, workspace::workspace::{Workspace, WorkspaceId}};

use super::shouldupdatedb::open_and_update_db;

pub async fn switch(branch_name: &String, workspace_dir: &PathBuf) -> Result<(), PVCSError>{
    let mut workspace_db = open_workspace_db(workspace_dir).await?;
    let workspace = get_workspace(&mut workspace_db).await?;
    let local_config = LocalConfig::read(&LocalConfig::path())?;
    let Some(login_session) = local_config.sessions.get(&workspace.server_url) else {
        return Err(PVCSError::CommandError(format!("You are not signed in to {}", &workspace.server_url.server_url)));
    };
    let mut db = open_and_update_db(&workspace.server_url, &login_session.access_token, workspace_dir).await?;

    let Some(switch_branch) = Branch::get_from_full_branch_name(&mut db, &branch_name).await? else {
        return Err(PVCSError::SwitchCommitError(format!("Branch {} not found", &branch_name)));
    };

    let parent = match switch_branch.branch_id.get_latest_commit(&mut db).await? {
        Some(latest_commit) => Parent::Commit(latest_commit.commit_id),
        None => Parent::Branch(switch_branch.branch_id.clone()),
    };

    Workspace::update_by_workspace_id(WorkspaceId::default())
        .working_parent(parent)
        .exec(&mut workspace_db)
        .await?;

    Ok(())
}
