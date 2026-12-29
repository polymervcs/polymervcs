use std::collections::HashSet;

use toasty::{Db, migration::MigrationSet, stmt::Value};
use tokio::sync::Mutex;

pub static DB_MIGRATIONS: MigrationSet = toasty::embed_migrations!("toasty/db");
pub(crate) static WORKSPACE_MIGRATIONS: MigrationSet = toasty::embed_migrations!("toasty/workspace");

// Turso can panic when two connections make the first write to a new database at once, so only one migrates at a time:
// https://github.com/tursodatabase/turso/issues/12546
static MIGRATING: Mutex<()> = Mutex::const_new(());

pub async fn migrate(db: &Db, migrations: &MigrationSet) -> Result<(), anyhow::Error> {
    // `MigrationSet::apply` takes the write lock even when there's nothing to apply, so opening an up-to-date database
    // would wait for whatever is writing to it
    if is_up_to_date(migrations, &applied_migrations(db).await) {
        return Ok(());
    }

    let _migrating = MIGRATING.lock().await;
    // Whatever held the lock may have applied them
    let mut applied = applied_migrations(db).await;
    while !is_up_to_date(migrations, &applied) {
        let Err(err) = migrations.apply(db).await else { break };
        // Another process opening the database can apply a migration first, which makes applying it here fail
        let applied_now = applied_migrations(db).await;
        if applied_now.len() <= applied.len() {
            return Err(err.into());
        }
        applied = applied_now;
    }
    Ok(())
}

fn is_up_to_date(migrations: &MigrationSet, applied: &HashSet<u64>) -> bool {
    migrations.migrations().iter().all(|migration| applied.contains(&migration.id()))
}

async fn applied_migrations(db: &Db) -> HashSet<u64> {
    let rows = toasty::sql::query("SELECT id FROM __toasty_migrations").exec(&mut db.clone()).await.unwrap_or_default();
    rows.into_iter()
        .filter_map(|row| match row {
            Value::Record(record) => match record.fields.first() {
                Some(Value::I64(id)) => u64::try_from(*id).ok(),
                _ => None,
            },
            _ => None,
        })
        .collect()
}

#[cfg(test)]
#[path = "../../test/common/unit/migrations.rs"]
mod tests;
