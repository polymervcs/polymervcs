pub(crate) mod op;

use std::{path::Path, time::Duration};

use common::{db::{blobsize::BlobSize, branch::{Branch, BranchId, DeletedBranch}, commit::DeletedCommit, lock::DeletedLock, repository::{Repository, RepositoryId}, user::UserId}, db_models, migrations::{DB_MIGRATIONS, migrate}, paths::{server_db_dir, server_db_path}};
use dioxus::prelude::*;
use toasty_driver_turso::Turso;

use crate::db::op::revision::bump_revision;

const DELETED_RETENTION: Duration = Duration::from_secs(60 * 60 * 24 * 30); //30 days

pub(crate) async fn open_server_db(server_dir: &Path) -> Result<toasty::Db, anyhow::Error> {
    let db_path = server_db_path(server_dir);
    let db = if db_path.try_exists()? {
        let db = toasty::Db::builder()
            .models(db_models())
            .build(Turso::file(&db_path))
            .await?;
        migrate(&db, &DB_MIGRATIONS).await?;
        db
    } else {
        info!("Initializing new database");
        tokio::fs::create_dir_all(server_db_dir(server_dir)).await?;
        let mut db =  toasty::Db::builder()
            .models(db_models())
            .build(Turso::file(&db_path))
            .await?;
        migrate(&db, &DB_MIGRATIONS).await?;
        let now = jiff::Timestamp::now();

        toasty::create!(Repository {
            repository_id: RepositoryId::ONLY,
            name: "Repository",
            commit_count: 0,
            blob_size: BlobSize { min: 1024, average: 512 * 1024, max: 10 * 1024 * 1024 },
            revision: 1,
            pruned_revision: 0,
        }).exec(&mut db).await?;

        toasty::create!(Branch {
            branch_id: BranchId::new(&now),
            name: "main",
            creation_time: now,
            user_id: UserId::NONE,
            revision: 1,
        }).exec(&mut db).await?;

        db
    };

    spawn_clear_expired_deletions(db.clone());

    Ok(db)
}

fn spawn_clear_expired_deletions(mut db: toasty::Db) {
    tokio::spawn(async move {
        loop {
            if let Err(err) = clear_expired_deletions(&mut db).await {
                error!("{:?}", err);
            }
            tokio::time::sleep(Duration::from_secs(60 * 60)).await;
        }
    });
}

async fn clear_expired_deletions(db: &mut dyn toasty::Executor) -> Result<(), anyhow::Error> {
    let cutoff = jiff::Timestamp::now() - DELETED_RETENTION;

    let mut tx = db.transaction().await?;
    let repository = bump_revision(&mut tx).await?;

    let expired_branches = DeletedBranch::filter(DeletedBranch::fields().time().le(&cutoff)).exec(&mut tx).await?;
    let expired_commits = DeletedCommit::filter(DeletedCommit::fields().time().le(&cutoff)).exec(&mut tx).await?;
    let expired_locks = DeletedLock::filter(DeletedLock::fields().time().le(&cutoff)).exec(&mut tx).await?;
    let expired_revisions = expired_branches.iter().map(|deleted| deleted.revision)
        .chain(expired_commits.iter().map(|deleted| deleted.revision))
        .chain(expired_locks.iter().map(|deleted| deleted.revision));

    let Some(pruned_revision) = expired_revisions.max() else {
        // Nothing changed, so clients shouldn't be told there's something to sync
        tx.rollback().await?;
        return Ok(());
    };

    Repository::update_by_repository_id(RepositoryId::ONLY)
        .pruned_revision(pruned_revision.max(repository.pruned_revision))
        .exec(&mut tx)
        .await?;
    DeletedBranch::filter(DeletedBranch::fields().time().le(&cutoff)).delete().exec(&mut tx).await?;
    DeletedCommit::filter(DeletedCommit::fields().time().le(&cutoff)).delete().exec(&mut tx).await?;
    DeletedLock::filter(DeletedLock::fields().time().le(&cutoff)).delete().exec(&mut tx).await?;
    tx.commit().await?;

    Ok(())
}