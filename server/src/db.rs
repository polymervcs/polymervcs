use std::path::PathBuf;

use common::{db::{blobsize::BlobSize, branch::{Branch, BranchId}, repository::{Repository, RepositoryId}, user::UserId}, db_dir, db_models, db_path, open_db, pvcserror::PVCSError};
use dioxus::{logger::tracing, prelude::*};
use toasty_driver_turso::Turso;

pub(crate) async fn open_server_db(current_dir: &PathBuf) -> Result<toasty::Db, PVCSError> {
    let db_path = db_path(current_dir);
    if db_path.try_exists()? {
        return open_db(current_dir).await;
    }

    tracing::info!("Initializing new database");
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

    Ok(db)
}
