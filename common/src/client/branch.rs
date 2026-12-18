use std::path::Path;

use serde::{Deserialize, Serialize};

use crate::{client::{ServerErrorMessage, refresh::ensure_fresh_session, transport::{SendToServer, client}}, db::{branch::{Branch, BranchDeleteBlocker, BranchId}, onetomany::branchparents::Parent, user::UserId}, get_workspace, open_workspace_db, workspace::op::{downloaddb::download_db, shouldupdatedb::open_and_update_db}, REQUEST_TIMEOUT};

pub async fn branch(parent: &Parent, name: &str, workspace_dir: &Path) -> Result<BranchId, anyhow::Error> {
    #[derive(Debug, Deserialize, Serialize, Clone)]
    pub struct BranchFromCommitArgs {
        pub name: String,
        pub user_id: UserId,
        pub working_parent: Parent,
    }

    let mut workspace_db = open_workspace_db(workspace_dir).await?;
    let workspace = get_workspace(&mut workspace_db).await?;
    let bearer_token = ensure_fresh_session(&workspace.server_url).await?.access_token;
    let _ = open_and_update_db(&workspace.server_url, &bearer_token, workspace_dir).await?;
    let extended_server_url = workspace.server_url.extend(&["api", "v1", "branch"])?.extended_server_url;
    
    let branch_id = client()
        .post(extended_server_url)
        .timeout(REQUEST_TIMEOUT)
        .bearer_auth(&bearer_token)
        .json(&BranchFromCommitArgs {
            name: name.to_owned(),
            working_parent: parent.clone(),
            user_id: workspace.user_id,
        })
        .send_to_server().await?
        .error_for_status_with_message().await?
        .json::<BranchId>().await?;

    download_db(&workspace.server_url, &bearer_token, workspace_dir).await?;
    Ok(branch_id)
}

pub async fn branch_from_working_parent(name: &str, workspace_dir: &Path) -> Result<(), anyhow::Error> {
    #[derive(Debug, Deserialize, Serialize, Clone)]
    pub struct BranchFromCommitArgs {
        pub name: String,
        pub user_id: UserId,
        pub working_parent: Parent,
    }

    let mut workspace_db = open_workspace_db(workspace_dir).await?;
    let workspace = get_workspace(&mut workspace_db).await?;
    let bearer_token = ensure_fresh_session(&workspace.server_url).await?.access_token;
    let _ = open_and_update_db(&workspace.server_url, &bearer_token, workspace_dir).await?;
    let extended_server_url = workspace.server_url.extend(&["api", "v1", "branch"])?.extended_server_url;
    
    client()
        .post(extended_server_url)
        .timeout(REQUEST_TIMEOUT)
        .bearer_auth(&bearer_token)
        .json(&BranchFromCommitArgs {
            name: name.to_owned(),
            working_parent: workspace.working_parent.clone(),
            user_id: workspace.user_id,
        })
        .send_to_server().await?
        .error_for_status_with_message().await?;

    download_db(&workspace.server_url, &bearer_token, workspace_dir).await?;
    Ok(())
}

pub async fn rename_branch(branch_id: &BranchId, name: &str, workspace_dir: &Path) -> Result<(), anyhow::Error> {
    #[derive(Serialize)]
    struct RenameBranchArgs {
        branch_id: BranchId,
        name: String,
    }
    
    let mut workspace_db = open_workspace_db(workspace_dir).await?;
    let workspace = get_workspace(&mut workspace_db).await?;
    let bearer_token = ensure_fresh_session(&workspace.server_url).await?.access_token;

    client()
        .patch(workspace.server_url.extend(&["api", "v1", "branch", "name"])?.extended_server_url)
        .timeout(REQUEST_TIMEOUT)
        .bearer_auth(&bearer_token)
        .json(&RenameBranchArgs { branch_id: *branch_id, name: name.to_owned() })
        .send_to_server().await?
        .error_for_status_with_message().await?;

    download_db(&workspace.server_url, &bearer_token, workspace_dir).await?;

    Ok(())
}

// Why the workspace can't delete a branch: the server's reasons, and the branch the workspace is on, which
// comes first. Its message is what the user is shown.
#[derive(Serialize, Deserialize, PartialEq, Eq, Debug, Clone, Copy, thiserror::Error)]
pub enum WorkspaceBranchDeleteBlocker {
    #[error("The workspace is on this branch, so switch to another branch before deleting it")]
    WorkspaceOnBranch,
    #[error(transparent)]
    Branch(#[from] BranchDeleteBlocker),
}

#[must_use = "a blocker means the delete must be refused"]
pub async fn get_branch_delete_blocker(db: &mut dyn toasty::Executor, working_parent: &Parent, branch_id: &BranchId) -> Result<Result<(), WorkspaceBranchDeleteBlocker>, anyhow::Error> {
    if *working_parent == Parent::Branch(*branch_id) {
        return Ok(Err(WorkspaceBranchDeleteBlocker::WorkspaceOnBranch));
    }

    Ok(branch_id.get_delete_blocker(db).await?.map_err(WorkspaceBranchDeleteBlocker::from))
}

pub async fn delete_branch(branch_id: &BranchId, workspace_dir: &Path) -> Result<(), anyhow::Error> {
    let mut workspace_db = open_workspace_db(workspace_dir).await?;
    let workspace = get_workspace(&mut workspace_db).await?;
    let bearer_token = ensure_fresh_session(&workspace.server_url).await?.access_token;
    let mut db = open_and_update_db(&workspace.server_url, &bearer_token, workspace_dir).await?;

    // Deleted elsewhere since the caller found it. The blockers would take it for the root, as it has no parent.
    if Branch::filter_by_branch_id(branch_id).first().exec(&mut db).await?.is_none() {
        return Err(anyhow::anyhow!("The branch no longer exists"));
    }
    if let Err(blocker) = get_branch_delete_blocker(&mut db, &workspace.working_parent, branch_id).await? {
        return Err(blocker.into());
    }

    let branch_id_segment = branch_id.to_string();
    client()
        .delete(workspace.server_url.extend(&["api", "v1", "branch", branch_id_segment.as_str()])?.extended_server_url)
        .timeout(REQUEST_TIMEOUT)
        .bearer_auth(&bearer_token)
        .send_to_server().await?
        .error_for_status_with_message().await?;

    download_db(&workspace.server_url, &bearer_token, workspace_dir).await?;

    Ok(())
}

pub async fn rename_branch_name(full_branch_name: &str, name: &str, workspace_dir: &Path) -> Result<(), anyhow::Error> {
    let branch_id = find_branch_id(full_branch_name, workspace_dir).await?;
    rename_branch(&branch_id, name, workspace_dir).await
}

pub async fn delete_branch_name(full_branch_name: &str, workspace_dir: &Path) -> Result<(), anyhow::Error> {
    let branch_id = find_branch_id(full_branch_name, workspace_dir).await?;
    delete_branch(&branch_id, workspace_dir).await
}

async fn find_branch_id(full_branch_name: &str, workspace_dir: &Path) -> Result<BranchId, anyhow::Error> {
    let mut workspace_db = open_workspace_db(workspace_dir).await?;
    let workspace = get_workspace(&mut workspace_db).await?;
    let bearer_token = ensure_fresh_session(&workspace.server_url).await?.access_token;
    let mut db = open_and_update_db(&workspace.server_url, &bearer_token, workspace_dir).await?;

    match Branch::get_from_full_branch_name(&mut db, full_branch_name).await? {
        Some(branch) => Ok(branch.branch_id),
        None => Err(anyhow::anyhow!("Branch {} not found", full_branch_name)),
    }
}
