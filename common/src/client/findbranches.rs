use std::{collections::HashMap, path::PathBuf};

use serde::{Deserialize, Serialize};

use crate::{client::{BranchDisplayData, branch::get_branch_delete_blocker, refresh::ensure_fresh_session}, db::{branch::{Branch, BranchId}, onetomany::branchparents::Parent, repository::RepositoryId}, get_workspace, localconfig::localconfig::LocalConfig, open_db, open_workspace_db, workspace::op::shouldupdatedb::open_and_update_db};

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct FindBranchesArgs {
    pub repository_id: RepositoryId,
}

pub async fn find_branches<'a>(workspace_dir: &PathBuf) -> Result<Vec<Branch>, anyhow::Error> {
    let mut workspace_db = open_workspace_db(workspace_dir).await?;
    let workspace = get_workspace(&mut workspace_db).await?;
    let mut local_config = LocalConfig::read(&LocalConfig::path())?;
    let login_session = ensure_fresh_session(&mut local_config, &workspace.server_url).await?;
    let mut db = open_and_update_db(&workspace.server_url, &login_session.access_token, workspace_dir).await?;
    Ok(Branch::all().exec(&mut db).await?)
}

pub async fn find_branches_and_display_data(workspace_dir: &PathBuf) -> Result<Vec<BranchDisplayData>, anyhow::Error> {
    let mut db = open_db(&workspace_dir).await?;

    let branches = Branch::all().exec(&mut db).await?;

    Ok(branches.iter().map(|b| {
        BranchDisplayData { branch: b.clone() }
    }).collect())
}

pub async fn find_branch_delete_blockers(db: &mut dyn toasty::Executor, working_parent: &Parent) -> Result<HashMap<BranchId, String>, anyhow::Error> {
    let mut blockers = HashMap::new();
    for branch in Branch::all().exec(db).await? {
        if let Some(blocker) = get_branch_delete_blocker(db, working_parent, &branch.branch_id).await? {
            blockers.insert(branch.branch_id, blocker.to_string());
        }
    }

    Ok(blockers)
}
