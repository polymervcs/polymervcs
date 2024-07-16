use chrono::Utc;
use native_db::Database;
use serde::{Deserialize, Serialize};

use crate::{db::{lock::{Lock, LockId, LockType}, onetomany::repositorylocks::{RepositoryLocks, RepositoryLocksId}, repository::RepositoryId}, pvcserror::PVCSError};

use super::get_lock;

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct LockArgs {
    pub repository_id: RepositoryId,
    pub file_path: String,
}

pub fn lock(db: &Database, file_path: &String) -> Result<(), PVCSError> {
    let r = db.r_transaction()?;

    if let Some(_) = get_lock(&r, &RepositoryId::default(), &file_path)? {
        return Err(PVCSError::LockError(format!("Lock already exists for file {}", &file_path)));
    }

    let now = Utc::now();
    let lock_id = LockId::new(now);

    let rw = db.rw_transaction()?;
    rw.insert(Lock {
        lock_id: lock_id.clone(),
        file_path: file_path.clone(),
        lock_type: LockType::Active,
        creation_time: now,
    })?;
    rw.insert(RepositoryLocks {
        repository_locks_id: RepositoryLocksId::new(now),
        repository_id: RepositoryId::default(),
        lock_id: lock_id.clone(),
    })?;
    rw.commit()?;

    Ok(())
}