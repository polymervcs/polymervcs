use common::{db::{lock::{Lock, LockId, LockType}}};
use crate::db::op::revision::bump_revision;

#[allow(dead_code)] // Not exposed through the api yet
pub async fn lock(db: &mut dyn toasty::Executor, file_path: &String) -> Result<(), anyhow::Error> {
    let now = jiff::Timestamp::now();
    let lock_id = LockId::new(&now);

    let mut tx = db.transaction().await?;
    {
        bump_revision(&mut tx).await?;

        if Lock::filter_by_file_path(file_path).first().exec(&mut tx).await?.is_some() {
            return Err(anyhow::anyhow!("Lock already exists for file {}", &file_path));
        }

        toasty::create!(Lock {
            lock_id: lock_id.clone(),
            file_path: file_path.clone(),
            lock_type: LockType::Active,
            creation_time: now,
        }).exec(&mut tx).await?;
    }
    tx.commit().await?;

    Ok(())
}
