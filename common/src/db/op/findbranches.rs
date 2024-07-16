use native_db::Database;
use serde::{Deserialize, Serialize};

use crate::{db::{branch::Branch, onetomany::repositorybranches::{RepositoryBranches, RepositoryBranchesKey}, repository::{Repository, RepositoryId}}, pvcserror::PVCSError, workspace::workspace::{Workspace, WorkspaceId}};

use super::get_full_branch_name;

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct FindBranchesArgs {
    pub repository_id: RepositoryId,
}

pub fn find_branches<'a>(db: &Database<'a>, workspace_db: &Database<'a>) -> Result<Vec<String>, PVCSError> {
    let r = db.r_transaction()?;
    
    let Some(workspace) = workspace_db.r_transaction()?.get().primary::<Workspace>( WorkspaceId::default())? else {
        return Err(PVCSError::FindError("Active workspace does not exist".to_owned()));
    };

    let Some(repository) = r.get().primary::<Repository>(workspace.repository_id)? else {
        return Err(PVCSError::FindError("Active workspace does not exist".to_owned()));
    };

    Ok(r.scan().secondary::<RepositoryBranches>(RepositoryBranchesKey::repository_id)?
        .start_with(repository.repository_id)
        .filter_map(|rb| r.get().primary::<Branch>(rb.unwrap().branch_id).unwrap())
        .map(|b| get_full_branch_name(&r, &b.branch_id).unwrap())
        .collect()
    )   
}