use std::env;

use chrono::Utc;
use native_db::DatabaseBuilder;

use crate::{db::{lock::{Lock, LockId, LockType}, onetomany::repositorylocks::{RepositoryLocks, RepositoryLocksId}, workspace::{Workspace, WorkspaceId}}, vcerror::VCError};

use super::{get_lock, open::open};

pub fn lock(file_path: &String) -> Result<(), VCError> {
    let db_path = env::current_dir()?.join("vc.db");
    if !db_path.try_exists()? {
        return Err(VCError::CommitError("A version control repo does not seem to exist at in this directory".to_owned()));
    }

    let mut builder = DatabaseBuilder::new();
    let db = open(&db_path, &mut builder)?;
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