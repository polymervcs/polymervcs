use std::path::PathBuf;

use native_db::{Builder, Database};
use url::Url;

use crate::{client::createworkspace::download_blobs, db::MODELS, pvcserror::PVCSError};

pub async fn download_db<'a>(repo_url: &Url, bearer_token: &String, db_path: &'a PathBuf, blobs_dir: &PathBuf) -> Result<Database<'a>, PVCSError> {
    let create_workspace_url = repo_url.join("create-workspace").unwrap();
    let db_snapshot = reqwest::Client::new()
        .get(create_workspace_url.as_str())
        .send()
        .await?
        .error_for_status()?
        .bytes().await?;

    let mut new_db_path = db_path.clone();
    new_db_path.set_file_name("NEW_PVCS_DB");
    tokio::fs::write(&new_db_path, db_snapshot).await?;
    tokio::fs::rename(new_db_path, db_path).await?;

    let db = Builder::new().open(&MODELS, db_path)?;
    download_blobs(&repo_url, bearer_token, &db, blobs_dir).await?;

    Ok(db)
}