use std::path::PathBuf;

use crate::{client::refresh::ensure_fresh_session, get_working_parent_branch_and_commit, get_workspace, open_workspace_db, paths::RepoPath, workspace::op::shouldupdatedb::open_and_update_db};

#[expect(clippy::print_stdout, reason = "cmd's status command, which isn't finished")]
pub async fn status(workspace_dir: &PathBuf) -> Result<Vec<RepoPath>, anyhow::Error> {
    let mut workspace_db = open_workspace_db(workspace_dir).await?;
    let workspace = get_workspace(&mut workspace_db).await?;
    let login_session = ensure_fresh_session(&workspace.server_url).await?;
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
