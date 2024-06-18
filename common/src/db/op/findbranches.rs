use native_db::Database;

use crate::{db::{branch::Branch, onetomany::repositorybranches::{RepositoryBranches, RepositoryBranchesKey}, repository::Repository, workspace::{Workspace, WorkspaceId}}, vcerror::VCError};

use super::get_full_branch_name;

pub fn find_branches(db: &Database) -> Result<Vec<String>, VCError> {
    let r = db.r_transaction()?;
    
    let Some(workspace) = r.get().primary::<Workspace>( WorkspaceId::default().0)? else {
        return Err(VCError::FindError("Active workspace does not exist".to_owned()));
    };

    let Some(repository) = r.get().primary::<Repository>(workspace.repository_id.0)? else {
        return Err(VCError::FindError("Active workspace does not exist".to_owned()));
    };

    Ok(r.scan().secondary::<RepositoryBranches>(RepositoryBranchesKey::get_secondary_key_repository_id)?
        .start_with(repository.repository_id.0)
        .filter_map(|rb| r.get().primary::<Branch>(rb.branch_id.0).unwrap())
        .map(|b| get_full_branch_name(&r, &b.branch_id).unwrap())
        .collect()
    )   
}