use std::path::PathBuf;

use crate::{auth::validation::serverurl::ServerUrl, client::syncdb::sync_db};

pub async fn download_db(server_url: &ServerUrl, bearer_token: &str, workspace_dir: &PathBuf) -> Result<(), anyhow::Error> {
    sync_db(server_url, bearer_token, workspace_dir).await?;

    Ok(())
}
