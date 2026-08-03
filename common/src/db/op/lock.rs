use native_db::Database;
use serde::{Deserialize, Serialize};

use crate::{db::{datetime::DateTime, lock::{Lock, LockId, LockKey, LockType}, repository::RepositoryId}, pvcserror::PVCSError};

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct LockArgs {
    pub repository_id: RepositoryId,
    pub file_path: String,
}

pub fn lock(db: &Database, file_path: &String) -> Result<(), PVCSError> {
    if let Some(_) = db.r_transaction()?.get().secondary::<Lock>(LockKey::file_path, file_path.clone())? {
        return Err(PVCSError::LockError(format!("Lock already exists for file {}", &file_path)));
    }

    let now = DateTime(jiff::Timestamp::now());
    let lock_id = LockId::new(&now);

    let rw = db.rw_transaction()?;
    rw.insert(Lock {
        lock_id: lock_id.clone(),
        file_path: file_path.clone(),
        lock_type: LockType::Active,
        creation_time: now,
    })?;
    rw.commit()?;

    Ok(())
}