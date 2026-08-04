use serde::{Deserialize, Serialize};

use crate::{db::{datetime::DateTime, lock::{Lock, LockId, LockType}, op::lastupdated::touch_last_updated, repository::RepositoryId}, pvcserror::PVCSError};

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct LockArgs {
    pub repository_id: RepositoryId,
    pub file_path: String,
}

pub async fn lock(db: &mut dyn toasty::Executor, file_path: &String) -> Result<(), PVCSError> {
    if Lock::filter_by_file_path(file_path).first().exec(db).await?.is_some() {
        return Err(PVCSError::LockError(format!("Lock already exists for file {}", &file_path)));
    }

    let now = DateTime(jiff::Timestamp::now());
    let lock_id = LockId::new(&now);

    toasty::create!(Lock {
        lock_id: lock_id.clone(),
        file_path: file_path.clone(),
        lock_type: LockType::Active,
        creation_time: now,
    }).exec(db).await?;

    touch_last_updated(db).await?;

    Ok(())
}
