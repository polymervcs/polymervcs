pub(crate) mod op;

use std::{path::PathBuf, time::Duration};

use common::{client::syncdb::EDITED_RETENTION,db::{blobsize::BlobSize, branch::{Branch, BranchId, DeletedBranch, EditedBranch,}, commit::{DeletedCommit, EditedCommit}, repository::{Repository, RepositoryId}, user::UserId}, db_dir, db_models, db_path, open_db};
use dioxus::prelude::*;
use toasty_driver_turso::Turso;

pub(crate) async fn open_server_db(current_dir: &PathBuf) -> Result<toasty::Db, anyhow::Error> {
    let db_path = db_path(current_dir);
    let db = if db_path.try_exists()? {
        open_db(current_dir).await?
    } else {
        info!("Initializing new database");
        tokio::fs::create_dir_all(db_dir(current_dir)).await?;
        let mut db =  toasty::Db::builder()
            .models(db_models())
            .build(Turso::file(&db_path))
            .await?;
        db.push_schema().await?;
        let now = jiff::Timestamp::now();

        toasty::create!(Repository {
            repository_id: RepositoryId::default(),
            name: "Repository",
            commit_count: 0,
            blob_size: BlobSize { min: 1024, average: 512 * 1024, max: 10 * 1024 * 1024 },
            last_updated_time: now,
        }).exec(&mut db).await?;

        toasty::create!(Branch {
            branch_id: BranchId::new(&now),
            name: "main",
            creation_time: now,
            user_id: UserId::default(),
        }).exec(&mut db).await?;

        db
    };

    spawn_clear_expired_edits(db.clone());

    Ok(db)
}

fn spawn_clear_expired_edits(mut db: toasty::Db) {
    tokio::spawn(async move {
        loop {
            if let Err(err) = clear_expired_edits(&mut db).await {
                error!("{:?}", err);
            }
            tokio::time::sleep(Duration::from_secs(60 * 60)).await;
        }
    });
}

async fn clear_expired_edits(db: &mut dyn toasty::Executor) -> Result<(), anyhow::Error> {
    let cutoff = jiff::Timestamp::now() - EDITED_RETENTION;

    EditedBranch::filter(EditedBranch::fields().time().le(&cutoff)).delete().exec(db).await?;
    EditedCommit::filter(EditedCommit::fields().time().le(&cutoff)).delete().exec(db).await?;
    DeletedBranch::filter(DeletedBranch::fields().time().le(&cutoff)).delete().exec(db).await?;
    DeletedCommit::filter(DeletedCommit::fields().time().le(&cutoff)).delete().exec(db).await?;

    Ok(())
}