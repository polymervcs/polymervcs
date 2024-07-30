use std::path::PathBuf;

use native_db::{Builder, Database};
use reqwest::Client;
use url::Url;

use crate::{client::createworkspace::download_blobs, db::MODELS, pvcserror::PVCSError};

pub async fn download_db<'a>(client: &Client, repo_url: &Url, db_path: &'a PathBuf, blobs_dir: &PathBuf) -> Result<Database<'a>, PVCSError> {
    let create_workspace_url = repo_url.join("create-workspace").unwrap();
    let res = client.get(create_workspace_url.as_str())
        .send()
        .await?;

    let db_snapshot = match res.error_for_status() {
        Ok(db_snapshot) => db_snapshot.bytes().await?,
        Err(err) => { return Err(PVCSError::ReqwestError(err)); }
    };

    let mut new_db_path = db_path.clone();
    new_db_path.set_file_name("NEW_PVCS_DB");
    tokio::fs::write(&new_db_path, db_snapshot).await?;
    tokio::fs::rename(new_db_path, db_path).await?;

    let db = Builder::new().open(&MODELS, db_path)?;
    download_blobs(&client, &repo_url, &db, blobs_dir).await?;

    Ok(db)
}