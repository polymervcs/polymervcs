use std::path::PathBuf;

use native_db::Database;

use crate::{client::{self}, db::op, localconfig::cookiestore::cookie_store, open_db, open_workspace, pvcserror::PVCSError, workspace::{manytomany::workingancestries::WorkingAncestries, workspace::{Workspace, WorkspaceId}}};
use crate::client::createworkspace::download_db;

pub async fn update_db<'a>(db_path: &'a PathBuf, workspace_path: &'a PathBuf) -> Result<(Database<'a>, Database<'a>), PVCSError> {
    let db = open_db(&db_path)?;
    let workspace_db = open_workspace(&workspace_path)?;

    let r_workspace = workspace_db.r_transaction()?;
    let Some(workspace) = r_workspace.get().primary::<Workspace>( WorkspaceId::default())? else {
        return Err(PVCSError::SwitchError("Active workspace does not exist".to_owned()));
    };

    if r_workspace.scan().primary::<WorkingAncestries>()?.all().count() > 1 {
        return Err(PVCSError::SwitchError("Cannot switch branches with any pending changes".to_owned()));
    }

    let server_last_updated = client::lastupdated::last_updated(&workspace.repository_url).await?;
    let client_last_updated = op::lastupdated::last_updated(&db)?;
    
    if client_last_updated >= server_last_updated {
        return Ok((db, workspace_db));
    };

    let client = reqwest::Client::builder()
        .cookie_provider(cookie_store())
        .build()?;
    
    let create_workspace_url = &workspace.repository_url.join("create-workspace").unwrap();
    let res = client.get(create_workspace_url.as_str())
        .send()
        .await?;

    let db_snapshot = match res.error_for_status() {
        Ok(db_snapshot) => db_snapshot.bytes().await?,
        Err(err) => { return Err(PVCSError::ReqwestError(err)); }
    };

    download_db(&client, db_snapshot, &workspace.repository_url, db_path).await?;
    
    drop(db);
    drop(workspace_db);
    let db = open_db(&db_path)?;
    let workspace_db = open_workspace(&workspace_path)?;
    Ok((db, workspace_db))
}