use std::{collections::HashSet, path::Path};

use tokio::task::JoinSet;

use crate::{client::refresh::ensure_fresh_session, db::{branch::Branch, commit::Commit, diff::{decendent_paths, find_diffs}, manytomany::ancestry::Ancestry, onetomany::branchparents::Parent, workspaceid::WorkspaceId}, get_workspace, open_workspace_db, paths::{RepoPath, blobs_dir, delete_file_entry, delete_file_entry_except_ignored, workspace_absolute_path, write_file_entry}, workspace::{ignore::Ignore, manytomany::pendingfile::PendingFile, op::{refreshignored::{ignore_rules_folder, refresh_ignored_folders}, shouldupdatedb::open_and_update_db}, workspace::Workspace}};

// Callers (e.g. the GUI) downcast on this to show a specific message instead of a generic error.
#[derive(Debug)]
pub struct SwitchHasPendingChangesError;

impl std::fmt::Display for SwitchHasPendingChangesError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Cannot switch while the workspace has pending changes")
    }
}

impl std::error::Error for SwitchHasPendingChangesError {}

pub async fn switch(to: &Parent, workspace_dir: &Path) -> Result<(), anyhow::Error> {
    let (mut workspace_db, mut db, workspace) = open_for_switch(workspace_dir).await?;

    let to = match to {
        Parent::Branch(branch_id) => {
            if Branch::filter_by_branch_id(branch_id).first().exec(&mut db).await?.is_none() {
                return Err(anyhow::anyhow!("Branch {} not found", branch_id));
            }
            Branch::get_latest_working_parent(&mut db, branch_id).await?
        },
        Parent::Commit(commit_id) => Parent::Commit(*commit_id),
    };

    let ignore_rules_folders = move_working_parent(&mut db, &mut workspace_db, workspace.workspace_id, &workspace.working_parent, to, workspace_dir).await?;
    refresh_ignored_folders(workspace_dir, ignore_rules_folders).await
}

pub async fn switch_to_branch_name(full_branch_name: &str, workspace_dir: &Path) -> Result<(), anyhow::Error> {
    let (mut workspace_db, mut db, workspace) = open_for_switch(workspace_dir).await?;

    let Some(branch) = Branch::get_from_full_branch_name(&mut db, full_branch_name).await? else {
        return Err(anyhow::anyhow!("Branch {} not found", full_branch_name));
    };
    let to = Branch::get_latest_working_parent(&mut db, &branch.branch_id).await?;

    let ignore_rules_folders = move_working_parent(&mut db, &mut workspace_db, workspace.workspace_id, &workspace.working_parent, to, workspace_dir).await?;
    refresh_ignored_folders(workspace_dir, ignore_rules_folders).await
}

async fn open_for_switch(workspace_dir: &Path) -> Result<(toasty::Db, toasty::Db, Workspace), anyhow::Error> {
    let mut workspace_db = open_workspace_db(workspace_dir).await?;
    let workspace = get_workspace(&mut workspace_db).await?;

    if PendingFile::has_any(&mut workspace_db).await? {
        return Err(SwitchHasPendingChangesError.into());
    };
    if workspace.active_merge.is_some() {
        return Err(anyhow::anyhow!("Cannot switch while a merge is in progress"));
    }

    let bearer_token = ensure_fresh_session(&workspace.server_url).await?.access_token;
    let db = open_and_update_db(&workspace.server_url, &bearer_token, workspace_dir).await?;

    Ok((workspace_db, db, workspace))
}

// Rewrites the workspace's files from `from`'s commit to `to`'s and makes `to` the working parent. Unlike
// switch, a branch isn't moved on to its latest commit, and pending changes aren't checked for. Gives back the folders
// whose ignore rules may have changed, for refresh_ignored_folders.
pub(crate) async fn move_working_parent(db: &mut dyn toasty::Executor, workspace_db: &mut dyn toasty::Executor, workspace_id: WorkspaceId, from: &Parent, to: Parent, workspace_dir: &Path) -> Result<Vec<RepoPath>, anyhow::Error> {
    let files_matched_at = jiff::Timestamp::now();
    let from_commit = get_working_commit(db, from).await?;
    let to_commit = get_working_commit(db, &to).await?;

    let mut delete = vec![];
    let mut write = vec![];
    find_diffs(
        db,
        &mut delete,
        &mut write,
        from_commit.map(|commit| commit.root_file_id),
        to_commit.map(|commit| commit.root_file_id),
    ).await?;

    // Delete everything first, since some deleted paths get rewritten as a different kind of entry.
    // Ignored files in a deleted folder stay, unless they're committed or something is written in their place.
    let from_root = Ancestry::get_working_root(db, from).await?;
    let mut ignore = Ignore::new(workspace_dir);
    let mut ignore_rules_folders = vec![];
    for path in &delete {
        ignore_rules_folders.extend(ignore_rules_folder(path));
        let absolute_path = workspace_absolute_path(workspace_dir, path);
        // Already gone, which is where it needs to end up anyway
        if !absolute_path.try_exists()? { continue; }
        let tracked = match absolute_path.is_dir() {
            true => committed_paths(db, from_root.as_ref(), path).await?,
            false => HashSet::new(),
        };
        delete_file_entry_except_ignored(workspace_dir, &mut ignore, path, &tracked)?;
        // What's left was ignored by rules that may have gone with the rest of the folder
        if absolute_path.try_exists()? { ignore_rules_folders.push(path.clone()); }
    }

    // Folders are written first, one at a time, before any file: writing one that's there in another case renames it
    // (see write_file_entry), which Windows refuses while a file in it is open, and which a file being written in it at
    // the same time could race with
    let (folders, files): (Vec<_>, Vec<_>) = write.into_iter().partition(|(_, entry)| entry.is_dir());
    for (path, entry) in folders {
        ignore_rules_folders.extend(ignore_rules_folder(&path));
        let absolute_path = workspace_absolute_path(workspace_dir, &path);
        // An ignored file left where a folder is written goes, as one where a file is written is written over. A link
        // goes too, rather than having the folder written where it leads.
        if std::fs::symlink_metadata(&absolute_path).is_ok_and(|metadata| !metadata.is_dir()) {
            delete_file_entry(absolute_path.clone()).await?;
        }
        write_file_entry(absolute_path, blobs_dir(workspace_dir), entry).await?;
    }

    {
        let mut join_set = JoinSet::new();
        for (path, entry) in files {
            ignore_rules_folders.extend(ignore_rules_folder(&path));
            let absolute_path = workspace_absolute_path(workspace_dir, &path);
            if absolute_path.is_dir() {
                delete_file_entry(absolute_path.clone()).await?;
            }
            join_set.spawn(write_file_entry(absolute_path, blobs_dir(workspace_dir), entry));
        }
        join_set.join_all().await.into_iter().collect::<Result<(), _>>()?;
    }

    Workspace::update_by_workspace_id(workspace_id)
        .working_parent(to)
        .files_matched_at(files_matched_at)
        .exec(workspace_db)
        .await?;

    Ok(ignore_rules_folders)
}

// What the commit `root` is the root of has at or under `path`
async fn committed_paths(db: &mut dyn toasty::Executor, root: Option<&Ancestry>, path: &RepoPath) -> Result<HashSet<RepoPath>, anyhow::Error> {
    let Some(ancestry) = (match root {
        Some(root) => Ancestry::get_at_path(db, root, path).await?,
        None => None,
    }) else { return Ok(HashSet::new()); };
    let mut paths = HashSet::from([path.clone()]);
    paths.extend(decendent_paths(db, &ancestry.child_file_id).await?);
    Ok(paths)
}

async fn get_working_commit(db: &mut dyn toasty::Executor, working_parent: &Parent) -> Result<Option<Commit>, anyhow::Error> {
    Ok(match working_parent {
        Parent::Branch(branch_id) => branch_id.get_parent_commit(db).await?,
        Parent::Commit(commit_id) => {
            let Some(commit) = Commit::filter_by_commit_id(commit_id).first().exec(db).await? else {
                return Err(anyhow::anyhow!("Commit {:?} not found", commit_id));
            };
            Some(commit)
        },
    })
}

#[cfg(test)]
#[path = "../../../test/common/unit/client/switch.rs"]
mod tests;
