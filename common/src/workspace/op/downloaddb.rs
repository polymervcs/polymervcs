use std::path::PathBuf;

use crate::{auth::validation::serverurl::ServerUrl, client::createworkspace::download_blobs, db_path, pvcserror::PVCSError};

pub async fn download_db<'a>(server_url: &ServerUrl, bearer_token: &String, workspace_dir: &PathBuf) -> Result<(), PVCSError> {
    let db_url = server_url.extend(&["db"])?.extended_server_url;
    tracing::info!("download_db(): db_url: {db_url}");
    
    let db_snapshot = reqwest::Client::new()
        .get(db_url)
        .send()
        .await?
        .error_for_status()?
        .bytes().await?;

    let db_path = db_path(workspace_dir);
    let mut new_db_path = db_path.clone();
    new_db_path.set_file_name("NEW_PVCS_DB");
    tokio::fs::write(&new_db_path, db_snapshot).await?;
    tokio::fs::rename(new_db_path, &db_path).await?;

    download_blobs(&server_url, bearer_token, workspace_dir).await?;

    Ok(())
}