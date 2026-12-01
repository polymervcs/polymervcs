use std::path::PathBuf;

use crate::{auth::user::User, client::{refresh::ensure_fresh_session, transport::{SendToServer, client}}, get_workspace, localconfig::localconfig::LocalConfig, open_workspace_db, REQUEST_TIMEOUT};

pub async fn find_users(workspace_dir: &PathBuf) -> Result<Vec<User>, anyhow::Error> {
    let mut workspace_db = open_workspace_db(workspace_dir).await?;
    let workspace = get_workspace(&mut workspace_db).await?;
    let mut local_config = LocalConfig::read(&LocalConfig::path())?;
    let bearer_token = ensure_fresh_session(&mut local_config, &workspace.server_url).await?.access_token;

    Ok(client()
        .get(workspace.server_url.extend(&["api", "v1", "users"])?.extended_server_url)
        .timeout(REQUEST_TIMEOUT)
        .bearer_auth(&bearer_token)
        .send_to_server().await?
        .error_for_status()?
        .json::<Vec<User>>().await?)
}
