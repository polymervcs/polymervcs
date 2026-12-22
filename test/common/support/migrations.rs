//! Checks of the migrations in a package's `toasty/` folder. Checking them against the models also writes new ones:
//! toasty's own command-line tool can't, as it puts every model in a program into one database, and these are in three.

use std::{collections::BTreeMap, path::Path};

use toasty::{
    Db, ModelSet,
    migration::{History, HistoryEntry, MigrationSet, Snapshot, generate},
    schema::{db::{Migration, Schema}, diff::RenameHints},
    stmt::Value,
};
use toasty_driver_turso::Turso;
use uuid::Uuid;

use crate::migrations::migrate;

/// The environment variable that names a new migration, and has [`check_migrations`] write it
const NEW_MIGRATION: &str = "NEW_MIGRATION";

/// Fails if `models` have changed since the last migration in `dir`, or writes a migration with the changes if
/// `NEW_MIGRATION` names one. `migrations` are the ones in `dir`, and have to make every index the models have.
pub async fn check_migrations(models: ModelSet, dir: &Path, migrations: &MigrationSet) -> Result<(), anyhow::Error> {
    let db = Db::builder().models(models.clone()).build(Turso::in_memory()).await?;
    db.push_schema().await?;
    let history_path = dir.join("history.toml");
    let mut history = History::load(&history_path)?;
    let previous = match history.entries().last() {
        Some(entry) => Snapshot::load(dir.join("snapshots").join(&entry.snapshot_name))?.schema,
        None => Schema::default(),
    };

    let Some((sql, snapshot)) = new_migration(&db, &previous).await? else {
        let migrated = Db::builder().models(models).build(Turso::in_memory()).await?;
        migrate(&migrated, migrations).await?;
        assert_eq!(indexes(&migrated).await?, indexes(&db).await?, "the indexes the migrations make, and the models'");
        return Ok(());
    };
    let Ok(name) = std::env::var(NEW_MIGRATION) else {
        anyhow::bail!("The models have changed since the last migration in {}. Add one, as test/README.md explains.", dir.display());
    };
    anyhow::ensure!(
        !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || c == '_'),
        "{NEW_MIGRATION} can only have letters, digits and underscores",
    );

    let number = history.next_migration_number();
    let entry = HistoryEntry {
        // Random, so that migrations added on different branches don't share one. SQLite's integers are signed.
        id: Uuid::now_v7().as_u64_pair().1 & i64::MAX as u64,
        name: format!("{number:04}_{name}.sql"),
        snapshot_name: format!("{number:04}_snapshot.toml"),
        checksum: None,
    };
    let sql_path = dir.join("migrations").join(&entry.name);
    std::fs::create_dir_all(dir.join("migrations"))?;
    std::fs::create_dir_all(dir.join("snapshots"))?;
    std::fs::write(&sql_path, format!("{sql}\n"))?;
    snapshot.save(dir.join("snapshots").join(&entry.snapshot_name))?;
    history.add_entry(entry);
    history.save(&history_path)?;
    println!("Wrote {}. Check it before using it: a rename is written as a drop and an add.", sql_path.display());
    Ok(())
}

/// The SQL that changes the tables from `previous` to the ones in `db`, which has the models' tables, and the snapshot
/// to save with it. None if they're the same.
async fn new_migration(db: &Db, previous: &Schema) -> Result<Option<(String, Snapshot)>, anyhow::Error> {
    let Some(generated) = generate(db.capability(), previous, &db.schema().db, &RenameHints::new()) else {
        return Ok(None);
    };
    let Migration::Sql(mut sql) = generated.migration;

    // SQLite can't change a column, so toasty copies the table to a new one and drops the old one, which drops its
    // indexes too. toasty 0.12 only makes the ones that changed again, so this adds the others.
    for (name, (table, index_sql)) in indexes(db).await? {
        let is_rebuilt = sql.contains(&format!("ALTER TABLE \"_toasty_new_{table}\" RENAME TO \"{table}\""));
        if is_rebuilt && !sql.contains(&format!("INDEX \"{name}\" ON")) {
            sql.push_str(&format!("\n-- #[toasty::breakpoint]\n{index_sql};"));
        }
    }
    Ok(Some((sql, generated.snapshot)))
}

/// The indexes in `db`, by name: the table each is on, and the SQL that makes it. Leaves out primary keys', which are
/// made with their tables.
async fn indexes(db: &Db) -> Result<BTreeMap<String, (String, String)>, anyhow::Error> {
    let sql = "SELECT name, tbl_name, sql FROM sqlite_master WHERE type = 'index' AND sql IS NOT NULL";
    toasty::sql::query(sql).exec(&mut db.clone()).await?
        .into_iter()
        .map(|row| match row {
            Value::Record(record) => match record.fields.as_slice() {
                [Value::String(name), Value::String(table), Value::String(sql)] => {
                    Ok((name.clone(), (table.clone(), sql.replace("INDEX IF NOT EXISTS ", "INDEX "))))
                },
                other => anyhow::bail!("expected an index's name, table and SQL, got {other:?}"),
            },
            other => anyhow::bail!("expected a record, got {other:?}"),
        })
        .collect()
}

/// A database as version 0.1.0 made it, before there were migrations: it has the first migration's tables, and no
/// record of it.
pub async fn unmigrated_db(models: ModelSet, migrations: &MigrationSet) -> Result<Db, anyhow::Error> {
    let mut db = Db::builder().models(models).build(Turso::in_memory()).await?;
    let first = migrations.migrations().first().ok_or_else(|| anyhow::anyhow!("There are no migrations"))?;
    for statement in Migration::new_sql(first.sql().to_string()).statements() {
        toasty::sql::statement(statement).exec(&mut db).await?;
    }
    Ok(db)
}

/// Checks that a database from before there were migrations can be migrated, and migrated again.
pub async fn check_migrates_unmigrated_db(models: ModelSet, migrations: &MigrationSet) -> Result<(), anyhow::Error> {
    let db = unmigrated_db(models, migrations).await?;
    migrate(&db, migrations).await?;
    migrate(&db, migrations).await?;
    let report = migrations.apply(&db).await?;
    assert_eq!((report.applied(), report.skipped()), (0, migrations.migrations().len()));
    Ok(())
}

#[cfg(test)]
mod tests {
    use toasty::migration::MigrationFile;

    use super::*;

    mod before {
        #[derive(Debug, toasty::Embed)]
        pub enum Kind { Add, Changed { file_id: u64 } }

        #[derive(Debug, toasty::Model)]
        pub struct Item {
            #[key]
            pub id: u64,
            #[unique]
            pub name: String,
            #[index]
            pub size: u64,
            pub kind: Kind,
        }
    }

    mod after {
        #[derive(Debug, toasty::Embed)]
        pub enum Kind { Add, Changed { file_id: u64 }, Moved { moved_from: String } }

        #[derive(Debug, toasty::Model)]
        pub struct Item {
            #[key]
            pub id: u64,
            #[unique]
            pub name: String,
            #[index]
            pub size: u64,
            pub kind: Kind,
            #[index]
            pub note: Option<String>,
        }
    }

    async fn pushed_db(models: ModelSet) -> Result<Db, anyhow::Error> {
        let db = Db::builder().models(models).build(Turso::in_memory()).await?;
        db.push_schema().await?;
        Ok(db)
    }

    fn migration_set(sql: String) -> MigrationSet {
        MigrationSet::new(Box::leak(Box::new([MigrationFile::new(1, "0000_test.sql", sql.leak())])))
    }

    /// Adding a variant to an enum changes its column's `CHECK`, so the table is made again
    #[tokio::test]
    async fn a_table_made_again_keeps_its_rows_and_indexes() -> Result<(), anyhow::Error> {
        let mut old = pushed_db(toasty::models!(before::Item)).await?;
        let kind = before::Kind::Changed { file_id: 9 };
        toasty::create!(before::Item { id: 1, name: "one", size: 5, kind }).exec(&mut old).await?;
        let new = pushed_db(toasty::models!(after::Item)).await?;

        let (sql, snapshot) = new_migration(&new, &old.schema().db).await?.ok_or_else(|| anyhow::anyhow!("no changes"))?;
        migrate(&old, &migration_set(sql)).await?;

        assert_eq!(indexes(&old).await?, indexes(&new).await?);
        assert_eq!(indexes(&old).await?.len(), 3);
        let rows = toasty::sql::query("SELECT id, name, kind, kind_file_id FROM items").exec(&mut old).await?;
        let row = vec![Value::I64(1), Value::from("one"), Value::from("changed"), Value::I64(9)];
        assert_eq!(rows, [Value::record_from_vec(row)]);
        toasty::sql::statement("INSERT INTO items (id, name, size, kind, kind_moved_from) VALUES (2, 'two', 6, 'moved', 'x')")
            .exec(&mut old).await?;
        assert!(new_migration(&new, &snapshot.schema).await?.is_none(), "the snapshot has the changes");
        Ok(())
    }
}
