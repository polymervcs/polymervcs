use std::{collections::HashMap, path::PathBuf};

use serde::{Deserialize, Serialize};

use crate::{client::BranchDisplayData, db::{branch::Branch, repository::RepositoryId}, get_workspace, localconfig::localconfig::LocalConfig, open_db, open_workspace_db, pvcserror::PVCSError, workspace::op::shouldupdatedb::open_and_update_db};

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct FindBranchesArgs {
    pub repository_id: RepositoryId,
}

pub async fn find_branches<'a>(local_config: &LocalConfig, workspace_dir: &PathBuf) -> Result<Vec<Branch>, PVCSError> {
    let mut workspace_db = open_workspace_db(workspace_dir).await?;
    let workspace = get_workspace(&mut workspace_db).await?;
    let bearer_token = local_config.get_session_access_token(&workspace.user_id)?;
    let mut db = open_and_update_db(&workspace.repository_url, &bearer_token, workspace_dir).await?;
    Ok(Branch::all().exec(&mut db).await?)
}

pub async fn find_branches_and_display_data(workspace_dir: &PathBuf) -> Result<Vec<BranchDisplayData>, PVCSError> {
    let mut db = open_db(&workspace_dir).await?;

    let branches = Branch::all().exec(&mut db).await?;

    Ok(branches.iter().map(|b| {
        BranchDisplayData { branch: b.clone() }
    }).collect())
}
