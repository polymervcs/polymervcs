use std::path::PathBuf;

use crate::{db::branch::Branch, get_workspace, localconfig::localconfig::LocalConfig, open_db, open_workspace_db, pvcserror::PVCSError, workspace::op::{downloaddb::download_db, shouldupdatedb::should_update_db}};

pub async fn status<'a>(local_config: &LocalConfig, db_path: &PathBuf, workspace_db_path: &PathBuf, blobs_dir: &PathBuf) -> Result<Vec<String>, PVCSError> {
    let db = open_db(db_path)?;
    let workspace_db = open_workspace_db(workspace_db_path)?;
    let workspace = get_workspace(&workspace_db)?;
    let bearer_token = local_config.get_session_access_token(&workspace.user_id)?;

    let db = if should_update_db(&workspace.repository_url, &bearer_token, &db).await? {
        download_db(&workspace.repository_url, &bearer_token, &db_path, &blobs_dir).await?
    } else {
        db
    };
    
    let branch_name = match db.r_transaction()?.get().primary::<Branch>(&workspace.working_branch_id)? {
        Some(branch) => branch.name,
        None => "(none)".to_owned(),
    };

    println!("workspace: {}", workspace.name);
    println!("branch: {}", branch_name);

    // let mut files = workspace_db.r_transaction()?.scan().primary::<WorkingAncestries>()?.all()?
    //     .filter_map(|w| w.ok())
    //     .map(|w| w.path)
    //     .collect::<Vec<_>>();
    // files.sort();

    //Ok(files)

    Ok(vec![])
}