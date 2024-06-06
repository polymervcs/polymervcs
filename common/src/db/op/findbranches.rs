use std::env;

use native_db::DatabaseBuilder;

use crate::{db::{branch::Branch, onetomany::repositorybranches::{RepositoryBranches, RepositoryBranchesKey}, repository::Repository, workspace::{Workspace, WorkspaceId}}, vcerror::VCError};

use super::{get_full_branch_name, open::open};

pub fn find_branches() -> Result<Vec<String>, VCError> {
    let db_path = env::current_dir()?.join("vc.db");
    if !db_path.try_exists()? {
        return Err(VCError::CommitError("A version control repo does not seem to exist at in this directory".to_owned()));
    }

    let mut builder = DatabaseBuilder::new();
    let db = open(&db_path, &mut builder)?;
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