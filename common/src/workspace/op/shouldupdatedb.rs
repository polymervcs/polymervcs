use std::path::PathBuf;

use native_db::{Builder, Database};
use url::Url;

use crate::{client::lastupdated, db::{op, MODELS}, pvcserror::PVCSError, workspace::{manytomany::workingancestries::WorkingAncestries, workspace::{Workspace, WorkspaceId}}};

pub async fn should_update_db<'a>(server_url: &Url, bearer_token: &String, workspace_db: &Database<'a>, db_path: &'a PathBuf) -> Result<bool, PVCSError> {
    let Ok(db) = Builder::new().open(&MODELS, &db_path) else {
        return Err(PVCSError::RepositoryError("Workspace does not exist".to_owned()));
    };

    let r_workspace = workspace_db.r_transaction()?;
    let Some(_) = r_workspace.get().primary::<Workspace>( WorkspaceId::default())? else {
        return Err(PVCSError::SwitchError("Workspace does not exist".to_owned()));
    };

    if r_workspace.scan().primary::<WorkingAncestries>()?.all()?.count() > 1 {
        return Err(PVCSError::SwitchError("Workspace appears to have pending changes".to_owned()));
    }

    let server_last_updated = lastupdated::last_updated(&server_url, &bearer_token).await?;
    let client_last_updated = op::lastupdated::last_updated(&db)?;
    
    Ok(client_last_updated.0 < server_last_updated.0)
}