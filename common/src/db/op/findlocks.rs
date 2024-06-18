use native_db::Database;

use crate::{db::{lock::Lock, onetomany::repositorylocks::{RepositoryLocks, RepositoryLocksKey}, workspace::{Workspace, WorkspaceId}}, vcerror::VCError};

pub fn find_locks(db: &Database) -> Result<Vec<String>, VCError> {
    let r = db.r_transaction()?;
    
    let Some(workspace) = r.get().primary::<Workspace>( WorkspaceId::default().0)? else {
        return Err(VCError::FindError("Active workspace does not exist".to_owned()));
    };

    Ok(r.scan().secondary::<RepositoryLocks>(RepositoryLocksKey::get_secondary_key_repository_id)?
        .start_with(workspace.repository_id.0)
        .filter_map(|rb| r.get().primary::<Lock>(rb.lock_id.0).unwrap())
        .map(|l| l.file_path)
        .collect()
    )   
}