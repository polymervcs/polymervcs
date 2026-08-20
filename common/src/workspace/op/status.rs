use std::path::PathBuf;

use crate::{get_working_parent_branch_and_commit, get_workspace, localconfig::localconfig::LocalConfig, open_workspace_db, pvcserror::PVCSError, workspace::op::shouldupdatedb::open_and_update_db};

pub async fn status<'a>(workspace_dir: &PathBuf) -> Result<Vec<String>, PVCSError> {
    let mut workspace_db = open_workspace_db(workspace_dir).await?;
    let workspace = get_workspace(&mut workspace_db).await?;
    let local_config = LocalConfig::read(&LocalConfig::path())?;
    let Some(login_session) = local_config.sessions.get(&workspace.server_url) else {
        return Err(PVCSError::CommandError(format!("You are not signed in to {}", &workspace.server_url.server_url)));
    };
    let mut db = open_and_update_db(&workspace.server_url, &login_session.access_token, workspace_dir).await?;

    let ((branch, _), _) = get_working_parent_branch_and_commit(&mut db, &workspace.working_parent).await?;
    let branch_name = &branch.branch_id.get_full_branch_name(&mut db).await?;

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
