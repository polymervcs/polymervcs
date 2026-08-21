use std::path::PathBuf;

use crate::{auth::validation::serverurl::ServerUrl, client::{createworkspace::download_blobs, syncdb::sync_db}, pvcserror::PVCSError};

pub async fn download_db<'a>(server_url: &ServerUrl, bearer_token: &String, workspace_dir: &PathBuf) -> Result<(), PVCSError> {
    sync_db(server_url, bearer_token, workspace_dir).await?;

    download_blobs(&server_url, bearer_token, workspace_dir).await?;

    Ok(())
}