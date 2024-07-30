use std::path::PathBuf;

use native_db::{Builder, Database};

use crate::{client::lastupdated, db::{op, MODELS}, pvcserror::PVCSError, workspace::{manytomany::workingancestries::WorkingAncestries, workspace::{Workspace, WorkspaceId}}};

pub async fn should_update_db<'a>(workspace_db: &Database<'a>,  db_path: &'a PathBuf) -> Result<bool, PVCSError> {
    let db = Builder::new().open(&MODELS, &db_path)?;

    let r_workspace = workspace_db.r_transaction()?;
    let Some(workspace) = r_workspace.get().primary::<Workspace>( WorkspaceId::default())? else {
        return Err(PVCSError::SwitchError("Active workspace does not exist".to_owned()));
    };

    if r_workspace.scan().primary::<WorkingAncestries>()?.all().count() > 1 {
        return Err(PVCSError::SwitchError("Cannot switch branches with any pending changes".to_owned()));
    }

    let server_last_updated = lastupdated::last_updated(&workspace.repository_url).await?;
    let client_last_updated = op::lastupdated::last_updated(&db)?;
    
    Ok(client_last_updated < server_last_updated)
}