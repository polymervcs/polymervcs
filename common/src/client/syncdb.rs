use std::path::PathBuf;

use crate::{auth::validation::serverurl::ServerUrl, db_path, pvcserror::PVCSError};

pub async fn sync_db(server_url: &ServerUrl, bearer_token: &str, workspace_dir: &PathBuf) -> Result<(), PVCSError> {
    let local_db_path = db_path(workspace_dir);
    tokio::fs::create_dir_all(local_db_path.parent().unwrap()).await?;

    let db = turso::sync::Builder::new_remote(local_db_path.to_str().expect("workspace db path is not valid UTF-8"))
        .with_remote_url(server_url.to_url()?.to_string())
        .with_auth_token(bearer_token.to_string())
        .bootstrap_if_empty(true)
        .build()
        .await?;

    while db.pull().await? {}

    Ok(())
}
