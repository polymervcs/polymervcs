use serde::{Deserialize, Serialize};

use common::{db::{lock::{Lock, LockId, LockType}}, pvcserror::PVCSError};
use crate::db::op::lastupdated::touch_last_updated;

pub async fn lock(db: &mut dyn toasty::Executor, file_path: &String) -> Result<(), PVCSError> {
    if Lock::filter_by_file_path(file_path).first().exec(db).await?.is_some() {
        return Err(PVCSError::LockError(format!("Lock already exists for file {}", &file_path)));
    }

    let now = jiff::Timestamp::now();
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
