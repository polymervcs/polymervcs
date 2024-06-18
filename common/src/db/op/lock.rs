use chrono::Utc;
use native_db::Database;

use crate::{db::{lock::{Lock, LockId, LockType}, onetomany::repositorylocks::{RepositoryLocks, RepositoryLocksId}, workspace::{Workspace, WorkspaceId}}, vcerror::VCError};

use super::get_lock;

pub fn lock(db: &Database, file_path: &String) -> Result<(), VCError> {
    let r = db.r_transaction()?;

    let Some(workspace) = r.get().primary::<Workspace>( WorkspaceId::default().0)? else {
        return Err(VCError::CommitError("Active workspace does not exist".to_owned()));
    };

    if let Some(_) = get_lock(r, &workspace.repository_id, &file_path)? {
        return Err(VCError::LockError(format!("Lock already exists for file {}", &file_path)));
    }

    let now = Utc::now();
    let lock_id = LockId::new(now);

    let rw = db.rw_transaction()?;
    rw.insert(Lock {
        lock_id: lock_id.clone(),
        file_path: file_path.to_string(),
        lock_type: LockType::Active,
        creation_time: now,
    })?;
    rw.insert(RepositoryLocks {
        repository_locks_id: RepositoryLocksId::new(now),
        repository_id: workspace.repository_id,
        lock_id: lock_id.clone(),
    })?;
    rw.commit()?;

    Ok(())
}