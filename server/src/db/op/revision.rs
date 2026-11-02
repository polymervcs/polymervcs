use std::time::{Duration, Instant};

use common::db::repository::{Repository, RepositoryId};

const WRITE_LOCK_TIMEOUT: Duration = Duration::from_secs(10);

// Has to be the first statement of a write's transaction. Its UPDATE takes the database's single write
// lock, held until the transaction ends, so revisions commit in the order they're handed out and a client
// that has seen a revision can't later be missing rows from an earlier one. A read first would pin a
// snapshot, and the UPDATE would then fail for good if another writer had since committed. Turso doesn't
// wait for the lock itself, so the wait happens here. Returns the repository as of the new revision.
//
// A write's validity checks go after this, since nothing can change what they read until it commits. A
// refused write just returns its error: dropping the transaction rolls back the bump.
pub async fn bump_revision(tx: &mut toasty::Transaction<'_>) -> Result<Repository, anyhow::Error> {
    exec_taking_write_lock(tx, "UPDATE repositories SET revision = revision + 1").await?;

    let Some(repository) = Repository::filter_by_repository_id(RepositoryId::default()).first().exec(tx).await? else {
        return Err(anyhow::anyhow!("Could not read Repository table"));
    };

    Ok(repository)
}

// The same, for writes to tables clients don't sync: they have nothing new to fetch, so the revision stays.
pub async fn take_write_lock(tx: &mut toasty::Transaction<'_>) -> Result<(), anyhow::Error> {
    exec_taking_write_lock(tx, "UPDATE repositories SET revision = revision").await
}

async fn exec_taking_write_lock(tx: &mut toasty::Transaction<'_>, sql: &str) -> Result<(), anyhow::Error> {
    let deadline = Instant::now() + WRITE_LOCK_TIMEOUT;
    let mut delay = Duration::from_millis(1);
    loop {
        match toasty::sql::statement(sql).exec(&mut *tx).await {
            Ok(_) => return Ok(()),
            Err(err) if err.is_serialization_failure() && Instant::now() < deadline => {
                tokio::time::sleep(delay).await;
                delay = (delay * 2).min(Duration::from_millis(100));
            },
            Err(err) => return Err(err.into()),
        }
    }
}
