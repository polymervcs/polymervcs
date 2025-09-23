use std::{collections::HashMap, path::PathBuf};

use serde::{Deserialize, Serialize};

use crate::{db::{branch::{Branch, BranchId}, repository::RepositoryId, user::User}, get_workspace, localconfig::localconfig::LocalConfig, open_db, open_workspace_db, pvcserror::PVCSError, workspace::op::shouldupdatedb::open_and_update_db};

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct FindBranchesArgs {
    pub repository_id: RepositoryId,
}

pub async fn find_branches<'a>(local_config: &LocalConfig, workspace_dir: &PathBuf) -> Result<Vec<Branch>, PVCSError> {
    let workspace_db = open_workspace_db(workspace_dir).await?;
    let workspace = get_workspace(&workspace_db)?;
    let bearer_token = local_config.get_session_access_token(&workspace.user_id)?;
    let db = open_and_update_db(&workspace.repository_url, &bearer_token, workspace_dir).await?;
    Ok(db.r_transaction()?.scan().primary::<Branch>()?.all()?
        .filter_map(|b| b.ok())
        .collect()
    )
}

#[derive(Debug, Clone)]
pub struct BranchDisplayData {
    pub branch: Branch,
    pub user_email: String,
}

pub async fn find_branches_and_display_data(workspace_dir: &PathBuf) -> Result<Vec<BranchDisplayData>, PVCSError> {
    let db = open_db(&workspace_dir).await?;
    let r = db.r_transaction()?;

    let branches: Vec<Branch> = r.scan().primary::<Branch>()?.all()?
        .filter_map(|b| b.ok())
        .collect();

    let mut branch_user_lookup = HashMap::new();
    let mut user_lookup  = HashMap::new();

    for branch in &branches {
        let Some(user) = r.get().primary::<User>(branch.user_id)? else { continue; };
        branch_user_lookup.insert(&branch.user_id.0, user.user_id.0);
        if user_lookup.contains_key(&user.user_id.0) { continue; };
        user_lookup.insert(user.user_id.0, user);
    }

    Ok(branches.iter().map(|b| {
        let user_name = branch_user_lookup.get(&b.user_id.0)
            .and_then(|u| user_lookup.get(u))
            .and_then(|u| Some(u.email.clone()))
            .unwrap_or_default();

        BranchDisplayData { branch: b.clone(), user_email: user_name }
    }).collect())
}