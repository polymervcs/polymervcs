use native_db::Database;
use serde::{Deserialize, Serialize};

use crate::{db::{branch::Branch, repository::{Repository, RepositoryId}}, pvcserror::PVCSError, workspace::workspace::{Workspace, WorkspaceId}};

use super::get_full_branch_name;

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct FindBranchesArgs {
    pub repository_id: RepositoryId,
}

pub fn find_branches<'a>(db: &Database<'a>, workspace_db: &Database<'a>) -> Result<Vec<String>, PVCSError> {
    let r = db.r_transaction()?;
    Ok(r.scan().primary::<Branch>()?.all()
        .filter_map(|b| b.ok())
        .map(|b| get_full_branch_name(&r, &b.branch_id).unwrap())
        .collect()
    )   
}