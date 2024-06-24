use native_db::Database;

use crate::{db::{branch::Branch, onetomany::repositorybranches::{RepositoryBranches, RepositoryBranchesKey}, repository::Repository, workspace::{Workspace, WorkspaceId}}, vcerror::VCError};

use super::get_full_branch_name;

pub fn find_branches(db: &Database) -> Result<Vec<String>, VCError> {
    let r = db.r_transaction()?;
    
    let Some(workspace) = r.get().primary::<Workspace>( WorkspaceId::default())? else {
        return Err(VCError::FindError("Active workspace does not exist".to_owned()));
    };

    let Some(repository) = r.get().primary::<Repository>(workspace.repository_id)? else {
        return Err(VCError::FindError("Active workspace does not exist".to_owned()));
    };

    Ok(r.scan().secondary::<RepositoryBranches>(RepositoryBranchesKey::repository_id)?
        .start_with(repository.repository_id)
        .filter_map(|rb| r.get().primary::<Branch>(rb.unwrap().branch_id).unwrap())
        .map(|b| get_full_branch_name(&r, &b.branch_id).unwrap())
        .collect()
    )   
}