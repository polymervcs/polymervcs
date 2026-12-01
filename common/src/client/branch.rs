use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::{client::{ServerErrorMessage, refresh::ensure_fresh_session, transport::{SendToServer, client}}, db::{branch::{Branch, BranchId}, onetomany::branchparents::Parent, user::UserId}, get_workspace, localconfig::localconfig::LocalConfig, open_workspace_db, workspace::op::{downloaddb::download_db, shouldupdatedb::open_and_update_db}, REQUEST_TIMEOUT};

pub async fn branch(parent: &Parent, name: &String, workspace_dir: &PathBuf) -> Result<BranchId, anyhow::Error> {
    #[derive(Debug, Deserialize, Serialize, Clone)]
    pub struct BranchFromCommitArgs {
        pub name: String,
        pub user_id: UserId,
        pub working_parent: Parent,
    }

    let mut workspace_db = open_workspace_db(workspace_dir).await?;
    let workspace = get_workspace(&mut workspace_db).await?;
    let mut local_config = LocalConfig::read(&LocalConfig::path())?;
    let bearer_token = ensure_fresh_session(&mut local_config, &workspace.server_url).await?.access_token;
    let _ = open_and_update_db(&workspace.server_url, &bearer_token, workspace_dir).await?;
    let extended_server_url = workspace.server_url.extend(&["api", "v1", "branch"])?.extended_server_url;
    
    let branch_id = client()
        .post(extended_server_url)
        .timeout(REQUEST_TIMEOUT)
        .bearer_auth(&bearer_token)
        .json(&BranchFromCommitArgs {
            name: name.clone(),
            working_parent: parent.clone(),
            user_id: workspace.user_id,
        })
        .send_to_server().await?
        .error_for_status_with_message().await?
        .json::<BranchId>().await?;

    let _ = download_db(&workspace.server_url, &bearer_token, workspace_dir).await?;
    Ok(branch_id)
}

pub async fn branch_from_working_parent(name: &String, workspace_dir: &PathBuf) -> Result<(), anyhow::Error> {
    #[derive(Debug, Deserialize, Serialize, Clone)]
    pub struct BranchFromCommitArgs {
        pub name: String,
        pub user_id: UserId,
        pub working_parent: Parent,
    }

    let mut workspace_db = open_workspace_db(workspace_dir).await?;
    let workspace = get_workspace(&mut workspace_db).await?;
    let mut local_config = LocalConfig::read(&LocalConfig::path())?;
    let bearer_token = ensure_fresh_session(&mut local_config, &workspace.server_url).await?.access_token;
    let _ = open_and_update_db(&workspace.server_url, &bearer_token, workspace_dir).await?;
    let extended_server_url = workspace.server_url.extend(&["api", "v1", "branch"])?.extended_server_url;
    
    client()
        .post(extended_server_url)
        .timeout(REQUEST_TIMEOUT)
        .bearer_auth(&bearer_token)
        .json(&BranchFromCommitArgs {
            name: name.clone(),
            working_parent: workspace.working_parent.clone(),
            user_id: workspace.user_id,
        })
        .send_to_server().await?
        .error_for_status_with_message().await?;

    let _ = download_db(&workspace.server_url, &bearer_token, workspace_dir).await?;
    Ok(())
}

pub async fn rename_branch(branch_id: &BranchId, name: &String, workspace_dir: &PathBuf) -> Result<(), anyhow::Error> {
    #[derive(Serialize)]
    struct RenameBranchArgs {
        branch_id: BranchId,
        name: String,
    }
    
    let mut workspace_db = open_workspace_db(workspace_dir).await?;
    let workspace = get_workspace(&mut workspace_db).await?;
    let mut local_config = LocalConfig::read(&LocalConfig::path())?;
    let bearer_token = ensure_fresh_session(&mut local_config, &workspace.server_url).await?.access_token;

    client()
        .patch(workspace.server_url.extend(&["api", "v1", "branch", "name"])?.extended_server_url)
        .timeout(REQUEST_TIMEOUT)
        .bearer_auth(&bearer_token)
        .json(&RenameBranchArgs { branch_id: *branch_id, name: name.clone() })
        .send_to_server().await?
        .error_for_status_with_message().await?;

    download_db(&workspace.server_url, &bearer_token, workspace_dir).await?;

    Ok(())
}

pub async fn get_branch_delete_blocker(db: &mut dyn toasty::Executor, working_parent: &Parent, branch_id: &BranchId) -> Result<Option<&'static str>, anyhow::Error> {
    if *working_parent == Parent::Branch(*branch_id) {
        return Ok(Some("The workspace is on this branch, so switch to another branch before deleting it"));
    }

    branch_id.get_delete_blocker(db).await
}

pub async fn delete_branch(branch_id: &BranchId, workspace_dir: &PathBuf) -> Result<(), anyhow::Error> {
    let mut workspace_db = open_workspace_db(workspace_dir).await?;
    let workspace = get_workspace(&mut workspace_db).await?;
    let mut local_config = LocalConfig::read(&LocalConfig::path())?;
    let bearer_token = ensure_fresh_session(&mut local_config, &workspace.server_url).await?.access_token;
    let mut db = open_and_update_db(&workspace.server_url, &bearer_token, workspace_dir).await?;

    if let Some(blocker) = get_branch_delete_blocker(&mut db, &workspace.working_parent, branch_id).await? {
        return Err(anyhow::anyhow!(blocker));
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

pub async fn rename_branch_name(full_branch_name: &str, name: &String, workspace_dir: &PathBuf) -> Result<(), anyhow::Error> {
    let branch_id = find_branch_id(full_branch_name, workspace_dir).await?;
    rename_branch(&branch_id, name, workspace_dir).await
}

pub async fn delete_branch_name(full_branch_name: &str, workspace_dir: &PathBuf) -> Result<(), anyhow::Error> {
    let branch_id = find_branch_id(full_branch_name, workspace_dir).await?;
    delete_branch(&branch_id, workspace_dir).await
}

async fn find_branch_id(full_branch_name: &str, workspace_dir: &PathBuf) -> Result<BranchId, anyhow::Error> {
    let mut workspace_db = open_workspace_db(workspace_dir).await?;
    let workspace = get_workspace(&mut workspace_db).await?;
    let mut local_config = LocalConfig::read(&LocalConfig::path())?;
    let bearer_token = ensure_fresh_session(&mut local_config, &workspace.server_url).await?.access_token;
    let mut db = open_and_update_db(&workspace.server_url, &bearer_token, workspace_dir).await?;

    match Branch::get_from_full_branch_name(&mut db, full_branch_name).await? {
        Some(branch) => Ok(branch.branch_id),
        None => Err(anyhow::anyhow!("Branch {} not found", full_branch_name)),
    }
}
