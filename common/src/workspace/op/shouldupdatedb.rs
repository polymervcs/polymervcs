use std::path::PathBuf;

use native_db::Database;
use url::Url;

use crate::{client::lastupdated, db::op, open_db, pvcserror::PVCSError};

use super::downloaddb::download_db;

pub async fn open_and_update_db<'a>(repository_url: &Url, bearer_token: &String, workspace_dir: &PathBuf) -> Result<Database<'a>, PVCSError> {
    let db = open_db(&workspace_dir).await?;
    let db = if should_update_db(repository_url, &bearer_token, &db).await? {
        tracing::debug!("open_and_update_db(): Downloading updated database");
        download_db(&repository_url, &bearer_token, workspace_dir).await?;
        open_db(&workspace_dir).await?
    } else {
        tracing::debug!("open_and_update_db(): Skipping updating database");
        db
    };
    
    Ok(db)
}

async fn should_update_db<'a>(server_url: &Url, bearer_token: &String, db: &Database<'a>) -> Result<bool, PVCSError> {
    let server_last_updated = lastupdated::last_updated(&server_url, &bearer_token).await?;
    let client_last_updated = op::lastupdated::last_updated(db)?;
    
    Ok(client_last_updated.0 < server_last_updated.0)
}