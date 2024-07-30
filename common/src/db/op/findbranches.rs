use std::path::PathBuf;

use native_db::Builder;
use serde::{Deserialize, Serialize};

use crate::{db::{branch::Branch, repository::RepositoryId, MODELS}, localconfig::cookiestore::cookie_store, pvcserror::PVCSError, workspace::{op::{downloaddb::download_db, shouldupdatedb::should_update_db}, workspace::{Workspace, WorkspaceId}, WORKSPACE_MODELS}};

use super::get_full_branch_name;

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct FindBranchesArgs {
    pub repository_id: RepositoryId,
}

pub async fn find_branches<'a>(db_path: &PathBuf, workspace_db_path: &PathBuf, blobs_dir: &PathBuf) -> Result<Vec<String>, PVCSError> {
    let workspace_db = Builder::new().open(&WORKSPACE_MODELS, workspace_db_path)?;            
    let Some(workspace) = workspace_db.r_transaction()?.get().primary::<Workspace>( WorkspaceId::default())? else {
        return Err(PVCSError::SwitchError("Active workspace does not exist".to_owned()));
    };
            
    let client = reqwest::Client::builder()
        .cookie_provider(cookie_store())
        .build()?;

    if should_update_db(&workspace_db, &db_path).await? {
        let _ = download_db(&client, &workspace.repository_url, &db_path, &blobs_dir).await?;
    }

    let db = Builder::new().open(&MODELS, db_path)?;   
    let r = db.r_transaction()?;
    Ok(r.scan().primary::<Branch>()?.all()
        .filter_map(|b| b.ok())
        .map(|b| get_full_branch_name(&r, &b.branch_id).unwrap())
        .collect()
    )
}