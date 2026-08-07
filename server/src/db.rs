use std::path::PathBuf;

use common::{db::{blobsize::BlobSize, branch::{Branch, BranchId}, repository::{Repository, RepositoryId}, user::UserId}, pvcserror::PVCSError};
use dioxus::{logger::tracing, prelude::*};

pub(crate) async fn open_db(current_dir: &PathBuf) -> Result<toasty::Db, PVCSError> {
    if common::db_path(current_dir).try_exists()? {
        return common::open_db(current_dir).await;
    }

    tracing::info!("Initializing new database");
    let mut db = common::create_db(current_dir).await?;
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
