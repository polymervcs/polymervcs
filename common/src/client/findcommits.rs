use std::path::PathBuf;

use native_db::Builder;

use crate::{db::{commit::Commit, op::print_commit, MODELS}, localconfig::cookiestore::cookie_store, pvcserror::PVCSError, workspace::{op::{downloaddb::download_db, shouldupdatedb::should_update_db}, workspace::{Workspace, WorkspaceId}, WORKSPACE_MODELS}};

pub async fn find_commits<'a>(db_path: &PathBuf, workspace_db_path: &PathBuf, blobs_dir: &PathBuf) -> Result<Vec<String>, PVCSError> {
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
    Ok(r.scan().primary::<Commit>()?.all()
        .filter_map(|b| b.ok())
        .map(|c| print_commit(&r, &c.commit_id).unwrap())
        .collect()
    )
}