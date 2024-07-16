use native_db::Database;
use serde::{Deserialize, Serialize};

use crate::{db::{lock::Lock, onetomany::repositorylocks::{RepositoryLocks, RepositoryLocksKey}, repository::RepositoryId}, pvcserror::PVCSError, workspace::workspace::{Workspace, WorkspaceId}};

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct FindLocksArgs {
    pub repository_id: RepositoryId,
}

pub fn find_locks(db: &Database, workspace_db: &Database) -> Result<Vec<String>, PVCSError> {    
    let Some(workspace) = workspace_db.r_transaction()?.get().primary::<Workspace>( WorkspaceId::default())? else {
        return Err(PVCSError::FindError("Active workspace does not exist".to_owned()));
    };

    let r = db.r_transaction()?;
    Ok(r.scan().secondary::<RepositoryLocks>(RepositoryLocksKey::repository_id)?
        .start_with(workspace.repository_id)
        .filter_map(|rb| r.get().primary::<Lock>(rb.unwrap().lock_id).unwrap())
        .map(|l| l.file_path)
        .collect()
    )   
}