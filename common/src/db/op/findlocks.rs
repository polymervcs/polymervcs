use std::env;

use native_db::DatabaseBuilder;

use crate::{db::{lock::Lock, onetomany::repositorylocks::{RepositoryLocks, RepositoryLocksKey}, workspace::{Workspace, WorkspaceId}}, vcerror::VCError};

use super::open::open;

pub fn find_locks() -> Result<Vec<String>, VCError> {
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

    Ok(r.scan().secondary::<RepositoryLocks>(RepositoryLocksKey::get_secondary_key_repository_id)?
        .start_with(workspace.repository_id.0)
        .filter_map(|rb| r.get().primary::<Lock>(rb.lock_id.0).unwrap())
        .map(|l| l.file_path)
        .collect()
    )   
}