use std::path::PathBuf;

use crate::{db::{branch::{Branch, BranchId}, onetomany::branchparents::Parent}, get_working_parent_branch_and_commit, get_workspace_from_rw, localconfig::localconfig::LocalConfig, open_workspace_db, pvcserror::PVCSError, workspace::op::shouldupdatedb::open_and_update_db};

pub async fn status<'a>(local_config: &LocalConfig, workspace_dir: &PathBuf) -> Result<Vec<String>, PVCSError> {
    let workspace_db = open_workspace_db(workspace_dir)?;
    let workspace_db_rw = workspace_db.rw_transaction()?;
    let workspace = get_workspace_from_rw(&workspace_db_rw)?;
    let bearer_token = local_config.get_session_access_token(&workspace.user_id)?;
    let db = open_and_update_db(&workspace.repository_url, &bearer_token, workspace_dir).await?;
    let db_r = db.r_transaction()?;

    let ((branch, _), _) = get_working_parent_branch_and_commit(&db_r, &workspace.working_parent)?;
    let branch_name = &branch.branch_id.get_full_branch_name(&db_r)?;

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