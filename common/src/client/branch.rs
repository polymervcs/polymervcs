use std::path::PathBuf;

use serde::{Deserialize, Serialize};

use crate::{client::refresh::ensure_fresh_session, db::{branch::BranchId, onetomany::branchparents::Parent, user::UserId}, get_workspace, localconfig::localconfig::LocalConfig, open_workspace_db, workspace::op::{downloaddb::download_db, shouldupdatedb::open_and_update_db}, REQUEST_TIMEOUT};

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
    
    let branch_id = reqwest::Client::new()
        .post(extended_server_url)
        .timeout(REQUEST_TIMEOUT)
        .bearer_auth(&bearer_token)
        .json(&BranchFromCommitArgs {
            name: name.clone(),
            working_parent: parent.clone(),
            user_id: workspace.user_id,
        })
        .send().await?
        .error_for_status()?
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
    
    reqwest::Client::new()
        .post(extended_server_url)
        .timeout(REQUEST_TIMEOUT)
        .bearer_auth(&bearer_token)
        .json(&BranchFromCommitArgs {
            name: name.clone(),
            working_parent: workspace.working_parent.clone(),
            user_id: workspace.user_id,
        })
        .send().await?
        .error_for_status()?;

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

    reqwest::Client::new()
        .patch(workspace.server_url.extend(&["api", "v1", "branch", "name"])?.extended_server_url)
        .timeout(REQUEST_TIMEOUT)
        .bearer_auth(&bearer_token)
        .json(&RenameBranchArgs { branch_id: *branch_id, name: name.clone() })
        .send().await?
        .error_for_status()?;

    download_db(&workspace.server_url, &bearer_token, workspace_dir).await?;

    Ok(())
}