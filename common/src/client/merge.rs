use std::{collections::HashSet, path::{Path, PathBuf}};

use tempfile::TempDir;

use crate::{auth::validation::serverurl::ServerUrl, blobs_dir, client::{refresh::ensure_fresh_session, syncdb::download_blobs}, db::{self, blob::BlobId, branch::Branch, commit::CommitId, committedfile::CommittedFile, file::{FileEntry, FileId}, manytomany::ancestry::Ancestry, onetomany::branchparents::Parent, op::merge::{ConflictResolution, MergeFile, MergeFileType}}, delete_file_entry, get_working_parent_branch_and_commit, get_workspace, localconfig::{localconfig::LocalConfig, mergetool::MergeToolFiles}, open_db, open_workspace_db, workspace::{activemerge::ActiveMerge, manytomany::pendingfile::{PendingFile, PendingFileType}, op::shouldupdatedb::open_and_update_db, workspace::{Workspace, WorkspaceId}}, workspace_absolute_path, write_file_entry, REQUEST_TIMEOUT};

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
    authorize_start_merge(&workspace.server_url, &login_session.access_token).await?;
    let db = open_and_update_db(&workspace.server_url, &login_session.access_token, workspace_dir).await?;

    let Parent::Commit(latest_workspace_commit_id) = &workspace.working_parent else {
        return Err(anyhow::anyhow!("Branch does not exist"));
    };

    Ok((workspace_db, db, *latest_workspace_commit_id))
}

async fn authorize_start_merge(server_url: &ServerUrl, bearer_token: &str) -> Result<(), anyhow::Error> {
    reqwest::Client::new()
        .post(server_url.extend(&["api", "v1", "merge", "start"])?.extended_server_url)
        .timeout(REQUEST_TIMEOUT)
        .bearer_auth(bearer_token)
        .send().await?
        .error_for_status()?;
    Ok(())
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
    let (from_commit_id, conflicts, clean_files) = match &*workspace.active_merge {
        Some(ActiveMerge::ResolvingMerge { from_commit_id, conflicts, clean_files }) => (from_commit_id, conflicts, clean_files),
        Some(ActiveMerge::MergeReady { .. }) => return Err(anyhow::anyhow!("Merge has already been applied")),
        None => return Err(anyhow::anyhow!("No active merge")),
    };

    if conflicts.iter().any(|conflict| conflict.resolution.is_none()) {
        return Err(anyhow::anyhow!("All conflicts must be resolved before applying a merge"));
    }

    let mut db = open_db(workspace_dir).await?;
    let pending_files = workspace.pending_files().exec(&mut workspace_db).await?;
    if let Some(path) = find_clean_file_over_pending(&mut db, clean_files, &pending_files).await? {
        return Err(anyhow::anyhow!("Applying the merge would overwrite the pending changes at {}, so undo them first", path));
    }

    let Some(working_root) = Ancestry::get_working_root(&mut db, &workspace.working_parent).await? else {
        return Err(anyhow::anyhow!("Workspace has no commit to merge into"));
    };

    // Each clean file is made pending the way it would be had the change been made by hand, so the merge commit and undo both take it.
    // Everything is looked up before the disk is touched, so a missing file can't leave the merge half written.
    let deleted_paths = clean_files.iter()
        .filter(|clean_file| matches!(clean_file.merge_file_type, MergeFileType::Delete { .. }))
        .map(|clean_file| clean_file.path.as_str())
        .collect::<HashSet<_>>();
    let mut new_pending_files = vec![];
    let mut writes = vec![];
    for clean_file in clean_files.iter() {
        let pending_file_type = match clean_file.merge_file_type {
            MergeFileType::Add { added_file_id } => {
                writes.push((clean_file.path.clone(), get_committed_entry(&mut db, &added_file_id).await?));
                PendingFileType::Add
            },
            MergeFileType::Changed { changed_file_id } => {
                writes.push((clean_file.path.clone(), get_committed_entry(&mut db, &changed_file_id).await?));
                let Some(workspace_ancestry) = Ancestry::get_at_path(&mut db, &working_root, &clean_file.path).await? else {
                    return Err(anyhow::anyhow!("{} not found in the workspace's commit", clean_file.path));
                };
                PendingFileType::Changed { changed_file_id: workspace_ancestry.child_file_id }
            },
            MergeFileType::Delete { delete_file_id } => {
                // Like a folder deleted by hand, only the folder itself is pending and deleted, taking its contents with it
                if PendingFile::parent_paths(&clean_file.path).any(|parent_path| deleted_paths.contains(parent_path)) { continue; }
                PendingFileType::Delete { delete_file_id }
            },
        };
        new_pending_files.push((clean_file.path.clone(), pending_file_type, clean_file.is_dir));
    }

    download_missing_blobs(&workspace.server_url, workspace_dir, writes.iter().map(|(_, entry)| entry)).await?;

    // Delete first, since a path changed to a different kind of entry is deleted before it's rewritten
    for (path, pending_file_type, _) in &new_pending_files {
        if !matches!(pending_file_type, PendingFileType::Delete { .. }) { continue; }
        let absolute_path = workspace_absolute_path(workspace_dir, path);
        // Already gone, which is where it needs to end up anyway
        if !absolute_path.try_exists()? { continue; }
        delete_file_entry(absolute_path).await?;
    }

    let blobs_dir = blobs_dir(workspace_dir);
    // In path order, so a folder that was a file is replaced before anything is written under it
    for (path, entry) in writes {
        let absolute_path = workspace_absolute_path(workspace_dir, &path);
        if absolute_path.try_exists()? && absolute_path.is_dir() != entry.is_dir() {
            delete_file_entry(absolute_path.clone()).await?;
        }
        write_file_entry(absolute_path, blobs_dir.clone(), entry).await?;
    }

    let mut tx = workspace_db.transaction().await?;

    // Only folders' own pending changes can be left at or under the clean files (see find_clean_file_over_pending), and the merge replaces them
    let replaced_paths = new_pending_files.iter().map(|(path, ..)| path.as_str()).collect::<HashSet<_>>();
    for pending_file in pending_files {
        if replaced_paths.contains(pending_file.path.as_str()) || PendingFile::parent_paths(&pending_file.path).any(|parent_path| deleted_paths.contains(parent_path)) {
            pending_file.delete().exec(&mut tx).await?;
        }
    }

    for (path, pending_file_type, is_dir) in new_pending_files {
        toasty::create!(PendingFile {
            path,
            pending_file_type,
            is_dir,
            to_be_committed: true,
            workspace_id: WorkspaceId::default(),
        }).exec(&mut tx).await?;
    }

    Workspace::update_by_workspace_id(WorkspaceId::default())
        .active_merge(toasty::Json(Some(ActiveMerge::MergeReady {
            from_commit_id: *from_commit_id,
        })))
        .exec(&mut tx)
        .await?;

    tx.commit().await?;

    Ok(())
}

// Applying a clean file over a local change would lose it, so the clean file's path, anything under a clean delete,
// and folders deleted or renamed away locally all have to be free of pending changes.
// A folder's own pending change has nothing in it to lose, so it doesn't count.
async fn find_clean_file_over_pending<'a>(db: &mut dyn toasty::Executor, clean_files: &'a [MergeFile], pending_files: &[PendingFile]) -> Result<Option<&'a str>, anyhow::Error> {
    let pending_paths = pending_files.iter()
        .filter(|pending_file| !(pending_file.is_dir && matches!(pending_file.pending_file_type, PendingFileType::Changed { .. })))
        .map(|pending_file| pending_file.path.as_str())
        .collect::<HashSet<_>>();

    let moved_away_paths = find_moved_away_paths(db, pending_files).await?;

    Ok(clean_files.iter().find(|clean_file| {
        let path = clean_file.path.as_str();
        pending_paths.contains(path)
            || PendingFile::parent_paths(path).any(|parent_path| moved_away_paths.contains(parent_path))
            || (matches!(clean_file.merge_file_type, MergeFileType::Delete { .. }) && pending_paths.iter().any(|pending_path| PendingFile::parent_paths(pending_path).any(|parent_path| parent_path == path)))
    }).map(|clean_file| clean_file.path.as_str()))
}

// Paths deleted or renamed away locally. The merge writes to committed paths, so writing under one of these would bring it back.
async fn find_moved_away_paths(db: &mut dyn toasty::Executor, pending_files: &[PendingFile]) -> Result<HashSet<String>, anyhow::Error> {
    let mut moved_away_paths = HashSet::new();
    for pending_file in pending_files {
        match pending_file.pending_file_type {
            PendingFileType::Delete { .. } => { moved_away_paths.insert(pending_file.path.clone()); },
            PendingFileType::Renamed { renamed_file_id } | PendingFileType::RenamedAndChanged { renamed_and_changed_file_id: renamed_file_id } => {
                moved_away_paths.insert(PendingFile::renamed_from(db, &pending_file.path, &renamed_file_id).await?);
            },
            PendingFileType::Add | PendingFileType::Changed { .. } => (),
        }
    }
    Ok(moved_away_paths)
}

async fn ensure_parents_not_moved_away(db: &mut dyn toasty::Executor, pending_files: &[PendingFile], path: &str) -> Result<(), anyhow::Error> {
    let moved_away_paths = find_moved_away_paths(db, pending_files).await?;
    if let Some(parent_path) = PendingFile::parent_paths(path).find(|parent_path| moved_away_paths.contains(*parent_path)) {
        return Err(anyhow::anyhow!("{} has been deleted or renamed, so undo that before resolving {}", parent_path, path));
    }
    Ok(())
}

// Blobs normally arrive with the db sync, but any the local cache is missing are downloaded before the merge writes files from them.
// The server is only contacted when something's missing, so a merge with everything cached still works offline.
async fn download_missing_blobs(server_url: &ServerUrl, workspace_dir: &PathBuf, entries: impl IntoIterator<Item = &FileEntry>) -> Result<(), anyhow::Error> {
    let blobs_dir = blobs_dir(workspace_dir);
    let mut missing_blob_ids = HashSet::<BlobId>::new();
    for entry in entries {
        let FileEntry::File(blob_ids) = entry else { continue; };
        for blob_id in blob_ids {
            if !blobs_dir.join(blob_id.path()).try_exists()? {
                missing_blob_ids.insert(*blob_id);
            }
        }
    }
    if missing_blob_ids.is_empty() { return Ok(()); }

    let mut local_config = LocalConfig::read(&LocalConfig::path())?;
    let login_session = ensure_fresh_session(&mut local_config, server_url).await?;
    download_blobs(server_url, &login_session.access_token, workspace_dir, missing_blob_ids).await
}

async fn get_committed_entry(db: &mut dyn toasty::Executor, file_id: &FileId) -> Result<FileEntry, anyhow::Error> {
    let Some(committed_file) = CommittedFile::filter_by_file_id(file_id).first().exec(db).await? else {
        return Err(anyhow::anyhow!("CommittedFile with {:?} not found", file_id));
    };
    Ok(committed_file.entry.0)
}

// The merge tool's result for a conflict, in a temp dir that's removed when this is dropped
pub struct MergeToolOutput {
    path: String,
    merged_file: PathBuf,
    _temp_dir: TempDir,
}

// Waits for the merge tool to be closed. Only temp files are written, so the workspace can keep changing until the conflict is
// resolved with resolve_conflict_with_merge_tool_output.
pub async fn run_merge_tool(workspace_dir: &PathBuf, path: &str) -> Result<MergeToolOutput, anyhow::Error> {
    let Some(merge_tool) = LocalConfig::read(&LocalConfig::path())?.merge_tool else {
        return Err(anyhow::anyhow!("No merge tool is set in {}", LocalConfig::path().display()));
    };
    let Some(file_name) = Path::new(path).file_name() else {
        return Err(anyhow::anyhow!("{} has no file name", path));
    };

    // The dbs are closed before the merge tool is opened, since it can stay open for a while
    let (workspace_entry, ancestor_entry, incoming_entry, workspace_branch_name, incoming_branch_name) = {
        let mut workspace_db = open_workspace_db(workspace_dir).await?;
        let workspace = get_workspace(&mut workspace_db).await?;
        let pending_files = workspace.pending_files().exec(&mut workspace_db).await?;
        let (from_commit_id, conflicts) = match &*workspace.active_merge {
            Some(ActiveMerge::ResolvingMerge { from_commit_id, conflicts, .. }) => (from_commit_id, conflicts),
            Some(ActiveMerge::MergeReady { .. }) => return Err(anyhow::anyhow!("Merge has already been applied")),
            None => return Err(anyhow::anyhow!("No active merge")),
        };
        let Some(conflict) = conflicts.iter().find(|conflict| conflict.path == path) else {
            return Err(anyhow::anyhow!("No conflict found for {}", path));
        };

        let mut db = open_db(workspace_dir).await?;
        let ((_, workspace_branch_name), _) = get_working_parent_branch_and_commit(&mut db, &workspace.working_parent).await?;
        let incoming_branch_name = match Branch::get_from_commit_id(&mut db, from_commit_id).await? {
            Some(from_branch) => Some(from_branch.branch_id.get_full_branch_name(&mut db).await?),
            None => None,
        };
        // Checked before the merge tool's opened, so the merge isn't done for nothing
        ensure_parents_not_moved_away(&mut db, &pending_files, path).await?;

        // `from` is the workspace's version and `to` the incoming one, see db::op::merge::merge
        let workspace_entry = get_committed_entry(&mut db, &conflict.from).await?;
        // Files added on both sides get the incoming file as their ancestor (see db::op::merge::find_conflics), but have nothing in common
        let ancestor_entry = match conflict.ancestor == conflict.to {
            true => None,
            false => Some(get_committed_entry(&mut db, &conflict.ancestor).await?),
        };
        let incoming_entry = get_committed_entry(&mut db, &conflict.to).await?;
        download_missing_blobs(&workspace.server_url, workspace_dir, [&workspace_entry, &incoming_entry].into_iter().chain(&ancestor_entry)).await?;
        (workspace_entry, ancestor_entry, incoming_entry, workspace_branch_name, incoming_branch_name)
    };
    let workspace_title = format!("{} (workspace, {})", path, workspace_branch_name);
    let ancestor_title = match ancestor_entry {
        Some(_) => format!("{} (ancestor)", path),
        None => format!("{} (no common ancestor)", path),
    };
    let incoming_title = match incoming_branch_name {
        Some(incoming_branch_name) => format!("{} (incoming, {})", path, incoming_branch_name),
        None => format!("{} (incoming)", path),
    };

    // A folder per side keeps the file's name, so the merge tool can tell its type from the extension
    let temp_dir = tempfile::Builder::new().prefix("pvcs-merge-").tempdir()?;
    let [workspace_file, ancestor_file, incoming_file, merged_file] = ["workspace", "ancestor", "incoming", "merged"].map(|side| temp_dir.path().join(side).join(file_name));
    for file in [&workspace_file, &ancestor_file, &incoming_file, &merged_file] {
        tokio::fs::create_dir_all(file.parent().unwrap()).await?;
    }

    let blobs_dir = blobs_dir(workspace_dir);
    // Local edits are workspace changes too, so the merge starts from them
    let absolute_path = workspace_absolute_path(workspace_dir, &path.to_string());
    if absolute_path.is_file() {
        tokio::fs::copy(&absolute_path, &workspace_file).await?;
    } else {
        write_file_entry(workspace_file.clone(), blobs_dir.clone(), workspace_entry).await?;
    }
    match ancestor_entry {
        Some(ancestor_entry) => write_file_entry(ancestor_file.clone(), blobs_dir.clone(), ancestor_entry).await?,
        None => tokio::fs::write(&ancestor_file, []).await?,
    }
    write_file_entry(incoming_file.clone(), blobs_dir, incoming_entry).await?;
    merge_tool.merge(&MergeToolFiles {
        workspace: &workspace_file,
        workspace_title: &workspace_title,
        ancestor: &ancestor_file,
        ancestor_title: &ancestor_title,
        incoming: &incoming_file,
        incoming_title: &incoming_title,
        merged: &merged_file,
    }).await.map_err(|err| anyhow::anyhow!("{:#}, so {} is still unresolved", err, path))?;

    Ok(MergeToolOutput { path: path.to_string(), merged_file, _temp_dir: temp_dir })
}

pub async fn resolve_conflict_with_merge_tool_output(workspace_dir: &PathBuf, merge_tool_output: &MergeToolOutput) -> Result<(), anyhow::Error> {
    write_resolution(workspace_dir, &merge_tool_output.path, ConflictResolution::Merged, Some(&merge_tool_output.merged_file)).await
}

pub async fn resolve_conflict(workspace_dir: &PathBuf, path: &str, resolution: ConflictResolution) -> Result<(), anyhow::Error> {
    write_resolution(workspace_dir, path, resolution, None).await
}

// `merged_file` is the merge tool's result, which only a Merged resolution has
async fn write_resolution(workspace_dir: &PathBuf, path: &str, resolution: ConflictResolution, merged_file: Option<&Path>) -> Result<(), anyhow::Error> {
    if (resolution == ConflictResolution::Merged) != merged_file.is_some() {
        return Err(anyhow::anyhow!("Only a merge tool's result can resolve {} as merged", path));
    }

    let mut workspace_db = open_workspace_db(workspace_dir).await?;
    let workspace = get_workspace(&mut workspace_db).await?;
    let pending_files = workspace.pending_files().exec(&mut workspace_db).await?;
    let (from_commit_id, mut conflicts, clean_files) = match workspace.active_merge.0 {
        Some(ActiveMerge::ResolvingMerge { from_commit_id, conflicts, clean_files }) => (from_commit_id, conflicts, clean_files),
        Some(ActiveMerge::MergeReady { .. }) => return Err(anyhow::anyhow!("Merge has already been applied")),
        None => return Err(anyhow::anyhow!("No active merge")),
    };

    let Some(conflict) = conflicts.iter_mut().find(|conflict| conflict.path == path) else {
        return Err(anyhow::anyhow!("No conflict found for {}", path));
    };
    conflict.resolution = Some(resolution);
    // `from` is the workspace's version and `to` the incoming one, see db::op::merge::merge
    let workspace_file_id = conflict.from;

    let mut db = open_db(workspace_dir).await?;
    ensure_parents_not_moved_away(&mut db, &pending_files, path).await?;

    let pending_file = pending_files.into_iter().find(|pending_file| pending_file.path == path);

    // Local edits or a local delete are workspace changes too, so keeping the workspace's version leaves them on disk
    let keep_file_id = match resolution {
        ConflictResolution::KeepIncoming => Some(conflict.to),
        ConflictResolution::KeepWorkspace if pending_file.is_none() => Some(workspace_file_id),
        ConflictResolution::KeepWorkspace | ConflictResolution::Merged => None,
    };
    let absolute_path = workspace_absolute_path(workspace_dir, &path.to_string());
    if let Some(keep_file_id) = keep_file_id {
        let entry = get_committed_entry(&mut db, &keep_file_id).await?;
        download_missing_blobs(&workspace.server_url, workspace_dir, [&entry]).await?;
        write_file_entry(absolute_path, blobs_dir(workspace_dir), entry).await?;
    } else if let Some(merged_file) = merged_file {
        tokio::fs::create_dir_all(absolute_path.parent().unwrap()).await?;
        tokio::fs::copy(merged_file, &absolute_path).await?;
    }
    let wrote_file = keep_file_id.is_some() || merged_file.is_some();

    let mut tx = workspace_db.transaction().await?;

    // The merge commit takes the resolved file even when it's the same as the workspace's version, so it has to be pending
    match pending_file {
        None => {
            toasty::create!(PendingFile {
                path: path.to_string(),
                pending_file_type: PendingFileType::Changed { changed_file_id: workspace_file_id },
                is_dir: false,
                to_be_committed: true,
                workspace_id: WorkspaceId::default(),
            }).exec(&mut tx).await?;
        },
        // Written back over a local delete
        Some(mut pending_file) if wrote_file && matches!(pending_file.pending_file_type, PendingFileType::Delete { .. }) => {
            pending_file.update()
                .pending_file_type(PendingFileType::Changed { changed_file_id: workspace_file_id })
                .exec(&mut tx).await?;
        },
        Some(_) => (),
    }

    Workspace::update_by_workspace_id(WorkspaceId::default())
        .active_merge(toasty::Json(Some(ActiveMerge::ResolvingMerge {
            from_commit_id,
            conflicts,
            clean_files,
        })))
        .exec(&mut tx)
        .await?;

    tx.commit().await?;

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
