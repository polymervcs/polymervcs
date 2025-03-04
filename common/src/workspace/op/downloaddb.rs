use relative_path::RelativePathBuf;
use url::Url;

use crate::{client::createworkspace::download_blobs, pvcserror::PVCSError};

pub async fn download_db<'a>(server_url: &Url, bearer_token: &String, db_path: &RelativePathBuf, blobs_dir: &RelativePathBuf) -> Result<(), PVCSError> {
    let db_snapshot = reqwest::Client::new()
        .get(server_url.join("db")?)
        .send()
        .await?
        .error_for_status()?
        .bytes().await?;

    let mut new_db_path = db_path.clone();
    new_db_path.set_file_name("NEW_PVCS_DB");
    {
        let db_path = db_path.to_path("");
        let new_db_path = new_db_path.to_path("");
        tokio::fs::write(&new_db_path, db_snapshot).await?;
        tokio::fs::rename(new_db_path, db_path).await?;
    }

    download_blobs(&server_url, bearer_token, &db_path, blobs_dir).await?;

    Ok(())
}