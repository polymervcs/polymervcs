use std::path::PathBuf;

use native_db::transaction::RTransaction;

use crate::{db::{commit::{Commit, CommitId}, committedfile::CommittedFile, diff::find_diffs, onetomany::branchparents::Parent}, get_workspace_from_rw, localconfig::localconfig::LocalConfig, open_workspace_db, pvcserror::PVCSError, workspace::{manytomany::pendingfile::PendingFile, op::shouldupdatedb::open_and_update_db}};

pub async fn switch_to_commit(local_config: &mut LocalConfig, workspace_dir: &PathBuf, commit_id: CommitId) -> Result<(), PVCSError> {
    let config = LocalConfig::read(&LocalConfig::path())?;
    let Some(user_id) = config.get_active_user_id() else {
        return Err(PVCSError::SwitchBranchError("You do not appear to be logged in".to_owned()));
    };

    let workspace_db = open_workspace_db(workspace_dir)?;
    let workspace_db_rw = workspace_db.rw_transaction()?;
    let workspace = get_workspace_from_rw(&workspace_db_rw)?;

    if PendingFile::has_any_rw(&workspace_db_rw)? {
        return Err(PVCSError::SwitchHasPendingChangesError);
    };

    let bearer_token = local_config.get_session_access_token(&user_id)?;
    let db = open_and_update_db(&workspace.repository_url, &bearer_token, workspace_dir).await?;
    let db_r = db.r_transaction()?;

    let from_commit = match workspace.working_parent {
        Parent::Branch(branch_id) => todo!(),
        Parent::Commit(commit_id) => {
            let Some(commit) = Commit::get(&db_r, &commit_id)? else {
                return Err(PVCSError::SwitchCommitError(format!("Commit with id {:?} not found", &commit_id)));
            };
            commit
        },
    };

    let to_root_file = get_root_file_entry(&db_r, &commit_id)?;
    let from_root_file = get_root_file_entry(&db_r, &from_commit.commit_id)?;

    let diff = find_diffs(&db_r, &from_root_file, &to_root_file).await?;

    let mut new_workspace = workspace.clone();
    new_workspace.working_parent = Parent::Commit(commit_id);

    workspace_db_rw.update(workspace, new_workspace)?;
    workspace_db_rw.commit()?;

    Ok(())
}

fn get_root_file_entry(db_r: &RTransaction, commit_id: &CommitId) -> Result<CommittedFile, PVCSError> {
    let Some(commit) = Commit::get(&db_r, commit_id)? else {
        return Err(PVCSError::SwitchCommitError(format!("Commit with id {:?} not found", &commit_id)));
    };

    let Some(root_file) = CommittedFile::get(&db_r, &commit.root_file_id)? else {
        return Err(PVCSError::SwitchCommitError(format!("CommittedFile with id {:?} not found", &commit.root_file_id)));
    };

    if !root_file.entry.is_dir() {
        return Err(PVCSError::SwitchCommitError(format!("CommittedFile with id {:?} is a root FileEntry but is not a directory", &root_file.file_id)));
    }

    Ok(root_file)
}
