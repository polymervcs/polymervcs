use std::path::PathBuf;

use native_db::{Builder, Database};
use url::Url;

use crate::{client::createworkspace::download_blobs, db::MODELS, pvcserror::PVCSError};

pub async fn download_db<'a>(server_url: &Url, bearer_token: &String, db_path: &'a PathBuf, blobs_dir: &PathBuf) -> Result<Database<'a>, PVCSError> {
    let db_snapshot = reqwest::Client::new()
        .get(server_url.join("create-workspace")?)
        .send()
        .await?
        .error_for_status()?
        .bytes().await?;

    let mut new_db_path = db_path.clone();
    new_db_path.set_file_name("NEW_PVCS_DB");
    tokio::fs::write(&new_db_path, db_snapshot).await?;
    tokio::fs::rename(new_db_path, db_path).await?;

    let db = Builder::new().open(&MODELS, db_path)?;
    download_blobs(&server_url, bearer_token, &db, blobs_dir).await?;

    Ok(db)
}