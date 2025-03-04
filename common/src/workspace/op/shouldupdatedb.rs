use native_db::Database;
use relative_path::RelativePathBuf;
use url::Url;

use crate::{client::lastupdated, db::op, open_db, pvcserror::PVCSError};

pub async fn open_and_update_db<'a>(repository_url: &Url, bearer_token: &String, db_path: &RelativePathBuf, blobs_dir: &RelativePathBuf) -> Result<Database<'a>, PVCSError> {
    let db = open_db(&db_path)?;
    // let db = if should_update_db(repository_url, &bearer_token, &db).await? {
    //     download_db(&repository_url, &bearer_token, &db_path, &blobs_dir).await?;
    //     open_db(&db_path)?
    // } else {
    //     db
    // };
    Ok(db)
}

async fn should_update_db<'a>(server_url: &Url, bearer_token: &String, db: &Database<'a>) -> Result<bool, PVCSError> {
    let server_last_updated = lastupdated::last_updated(&server_url, &bearer_token).await?;
    let client_last_updated = op::lastupdated::last_updated(db)?;
    
    Ok(client_last_updated.0 < server_last_updated.0)
}