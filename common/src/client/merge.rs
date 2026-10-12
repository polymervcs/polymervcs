use std::path::PathBuf;

use crate::{client::refresh::ensure_fresh_session, db::{self, branch::Branch, commit::CommitId, onetomany::branchparents::Parent}, get_workspace, localconfig::localconfig::LocalConfig, open_workspace_db, workspace::{activemerge::ActiveMerge, op::shouldupdatedb::open_and_update_db, workspace::{Workspace, WorkspaceId}}};

pub async fn merge_from_branch(from_branch_name: &String, workspace_dir: &PathBuf) -> Result<(), anyhow::Error> {
    let (mut workspace_db, mut db, to_commit_id) = open_for_merge(workspace_dir).await?;

    let Some(from_branch) = Branch::get_from_full_branch_name(&mut db, from_branch_name).await? else {
        return Err(anyhow::anyhow!("Branch named {} not found", from_branch_name));
    };

    let Some(from_branch_latest_commit) = from_branch.branch_id.get_latest_commit(&mut db).await? else {
        return Err(anyhow::anyhow!("Branch named {} has no commits", from_branch_name));
    };

    start_merge(&mut workspace_db, &mut db, &to_commit_id, &from_branch_latest_commit.commit_id).await
}

pub async fn merge_from_commit(from_commit_id: &CommitId, workspace_dir: &PathBuf) -> Result<(), anyhow::Error> {
    let (mut workspace_db, mut db, to_commit_id) = open_for_merge(workspace_dir).await?;

    start_merge(&mut workspace_db, &mut db, &to_commit_id, from_commit_id).await
}

async fn open_for_merge(workspace_dir: &PathBuf) -> Result<(toasty::Db, toasty::Db, CommitId), anyhow::Error> {
    let mut workspace_db = open_workspace_db(workspace_dir).await?;
    let workspace = get_workspace(&mut workspace_db).await?;
    if workspace.active_merge.is_some() {
        return Err(anyhow::anyhow!("Merge already in progress"));
    };
    let mut local_config = LocalConfig::read(&LocalConfig::path())?;
    let login_session = ensure_fresh_session(&mut local_config, &workspace.server_url).await?;
    let db = open_and_update_db(&workspace.server_url, &login_session.access_token, workspace_dir).await?;

    let Parent::Commit(latest_workspace_commit_id) = &workspace.working_parent else {
        return Err(anyhow::anyhow!("Branch does not exist"));
    };

    Ok((workspace_db, db, *latest_workspace_commit_id))
}

async fn start_merge(workspace_db: &mut toasty::Db, db: &mut toasty::Db, to_commit_id: &CommitId, from_commit_id: &CommitId) -> Result<(), anyhow::Error> {
    let (conflicts, clean_files) = db::op::merge::merge(db, to_commit_id, from_commit_id).await?;

    Workspace::update_by_workspace_id(WorkspaceId::default())
        .active_merge(toasty::Json(Some(ActiveMerge::ResolvingMerge {
            from_commit_id: *from_commit_id,
            conflicts: toasty::Json(conflicts),
            clean_files: toasty::Json(clean_files),
        })))
        .exec(workspace_db)
        .await?;

    Ok(())
}

pub async fn apply_merge(workspace_dir: &PathBuf) -> Result<(), anyhow::Error> {
    let mut workspace_db = open_workspace_db(workspace_dir).await?;
    let workspace = get_workspace(&mut workspace_db).await?;
    let (from_commit_id, conflicts) = match &*workspace.active_merge {
        Some(ActiveMerge::ResolvingMerge { from_commit_id, conflicts, .. }) => (from_commit_id, conflicts),
        Some(ActiveMerge::MergeReady { .. }) => return Err(anyhow::anyhow!("Merge has already been applied")),
        None => return Err(anyhow::anyhow!("No active merge")),
    };

    if conflicts.iter().any(|conflict| !conflict.resolved) {
        return Err(anyhow::anyhow!("All conflicts must be resolved before applying a merge"));
    }

    Workspace::update_by_workspace_id(WorkspaceId::default())
        .active_merge(toasty::Json(Some(ActiveMerge::MergeReady {
            from_commit_id: *from_commit_id,
        })))
        .exec(&mut workspace_db)
        .await?;

    Ok(())
}

pub async fn cancel_merge(workspace_dir: &PathBuf) -> Result<(), anyhow::Error> {
    let mut workspace_db = open_workspace_db(workspace_dir).await?;
    let workspace = get_workspace(&mut workspace_db).await?;
    if workspace.active_merge.is_none() {
        return Err(anyhow::anyhow!("No active merge"));
    };

    Workspace::update_by_workspace_id(WorkspaceId::default())
        .active_merge(Option::None)
        .exec(&mut workspace_db)
        .await?;

    Ok(())
}
