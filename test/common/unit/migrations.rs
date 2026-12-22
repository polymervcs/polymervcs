//! The migrations of the repository and workspace databases: that they make the tables the models need, and that every
//! database can have them applied, whether it's new, up to date, or from before there were migrations. The server's auth
//! database has the same checks in `test/server/unit/auth/selfmanaged.rs`.

use std::path::Path;

use futures_util::future::try_join_all;
use toasty_driver_turso::Turso;

use super::*;
use crate::{
    db::{blobsize::BlobSize, repository::{Repository, RepositoryId}},
    db_models, open_db,
    paths::db_dir,
    testing::migrations::{check_migrates_unmigrated_db, check_migrations, unmigrated_db},
    workspace_models,
};

fn migrations_dir(name: &str) -> std::path::PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("toasty").join(name)
}

#[tokio::test]
async fn the_repository_migrations_match_the_models() -> Result<(), anyhow::Error> {
    check_migrations(db_models(), &migrations_dir("db"), &DB_MIGRATIONS).await
}

#[tokio::test]
async fn the_workspace_migrations_match_the_models() -> Result<(), anyhow::Error> {
    check_migrations(workspace_models(), &migrations_dir("workspace"), &WORKSPACE_MIGRATIONS).await
}

#[tokio::test]
async fn a_repository_database_from_before_migrations_is_migrated() -> Result<(), anyhow::Error> {
    check_migrates_unmigrated_db(db_models(), &DB_MIGRATIONS).await
}

#[tokio::test]
async fn a_workspace_database_from_before_migrations_is_migrated() -> Result<(), anyhow::Error> {
    check_migrates_unmigrated_db(workspace_models(), &WORKSPACE_MIGRATIONS).await
}

#[tokio::test]
async fn migrating_a_database_from_before_migrations_keeps_its_rows() -> Result<(), anyhow::Error> {
    let mut db = unmigrated_db(db_models(), &DB_MIGRATIONS).await?;
    // SQL rather than the model, which can gain columns that the first migration's table doesn't have
    toasty::sql::statement("INSERT INTO deleted_branches (branch_id, revision, time) VALUES (x'01', 7, 0)").exec(&mut db).await?;

    migrate(&db, &DB_MIGRATIONS).await?;

    let rows = toasty::sql::query("SELECT revision FROM deleted_branches").exec(&mut db).await?;
    assert_eq!(rows, [Value::record_from_vec(vec![Value::I64(7)])]);
    Ok(())
}

/// The GUI opens the same database for several things at once, and so can a new one be
#[tokio::test(flavor = "multi_thread")]
async fn a_new_database_can_be_opened_many_times_at_once() -> Result<(), anyhow::Error> {
    let workspace_dir = tempfile::tempdir()?;
    std::fs::create_dir_all(db_dir(workspace_dir.path()))?;

    let dbs = try_join_all((0..8).map(|_| {
        let workspace_dir = workspace_dir.path().to_path_buf();
        async move { tokio::spawn(async move { open_db(&workspace_dir).await }).await? }
    })).await?;

    for db in dbs {
        assert_eq!(applied_migrations(&db).await.len(), DB_MIGRATIONS.migrations().len());
    }
    Ok(())
}

/// Opening an up-to-date database only reads it, so it doesn't wait for a transaction that's writing to it
#[tokio::test]
async fn an_up_to_date_database_opens_during_a_write() -> Result<(), anyhow::Error> {
    let workspace_dir = tempfile::tempdir()?;
    std::fs::create_dir_all(db_dir(workspace_dir.path()))?;
    let mut db = open_db(workspace_dir.path()).await?;

    let mut tx = db.transaction().await?;
    toasty::create!(Repository {
        repository_id: RepositoryId::ONLY,
        name: "Repository",
        commit_count: 0,
        blob_size: BlobSize { min: 64, average: 256, max: 1024 },
        revision: 1,
        pruned_revision: 0,
    }).exec(&mut tx).await?;
    tokio::time::timeout(std::time::Duration::from_secs(5), open_db(workspace_dir.path())).await??;
    tx.commit().await?;
    Ok(())
}

#[tokio::test]
async fn a_migration_that_fails_is_an_error() -> Result<(), anyhow::Error> {
    static FAILS: MigrationSet = MigrationSet::new(&[toasty::migration::MigrationFile::new(1, "0000_fails.sql", "CREATE TABLE")]);
    let db = Db::builder().models(db_models()).build(Turso::in_memory()).await?;
    assert!(migrate(&db, &FAILS).await.is_err());
    assert!(applied_migrations(&db).await.is_empty());
    Ok(())
}
