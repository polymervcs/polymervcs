use std::{collections::HashSet, path::{Path, PathBuf}};

use tempfile::TempDir;

use crate::{REQUEST_TIMEOUT, auth::validation::serverurl::ServerUrl, client::{ServerErrorMessage, refresh::ensure_fresh_session, syncdb::download_blobs, transport::{SendToServer, client}}, db::{self, blob::BlobId, branch::Branch, commit::CommitId, committedfile::CommittedFile, diff::add_writes, file::{FileEntry, FileId}, manytomany::ancestry::Ancestry, onetomany::branchparents::Parent, op::merge::{ConflictKind, ConflictResolution, MergeFileType}, repository::{Repository, RepositoryId}, workspaceid::WorkspaceId}, get_working_parent_branch_and_commit, get_workspace, localconfig::{localconfig::LocalConfig, mergetool::MergeToolFiles}, open_db, open_workspace_db, paths::{RepoPath, blobs_dir, create_parent_dir, delete_file_entry, delete_file_entry_except_ignored, workspace_absolute_path, write_file_entry}, workspace::{activemerge::ActiveMerge, ignore::Ignore, manytomany::pendingfile::{PendingFile, PendingFileType}, mergedfile::{is_folder_change, MergedFile, MergedFileType, PreMergeFile}, op::{pending::{exists, snapshot_entry}, shouldupdatedb::open_and_update_db}, workspace::Workspace}};

pub async fn merge_from_branch(from_branch_name: &String, workspace_dir: &Path) -> Result<(), anyhow::Error> {
    let (mut workspace_db, mut db, workspace_id, to_commit_id) = open_for_merge(workspace_dir).await?;

    let Some(from_branch) = Branch::get_from_full_branch_name(&mut db, from_branch_name).await? else {
        return Err(anyhow::anyhow!("Branch named {} not found", from_branch_name));
    };

    let Some(from_branch_latest_commit) = from_branch.branch_id.get_latest_commit(&mut db).await? else {
        return Err(anyhow::anyhow!("Branch named {} has no commits", from_branch_name));
    };

    start_merge(&mut workspace_db, &mut db, workspace_id, &to_commit_id, &from_branch_latest_commit.commit_id).await
}

pub async fn merge_from_commit(from_commit_id: &CommitId, workspace_dir: &Path) -> Result<(), anyhow::Error> {
    let (mut workspace_db, mut db, workspace_id, to_commit_id) = open_for_merge(workspace_dir).await?;

    start_merge(&mut workspace_db, &mut db, workspace_id, &to_commit_id, from_commit_id).await
}

async fn open_for_merge(workspace_dir: &Path) -> Result<(toasty::Db, toasty::Db, WorkspaceId, CommitId), anyhow::Error> {
    let mut workspace_db = open_workspace_db(workspace_dir).await?;
    let workspace = get_workspace(&mut workspace_db).await?;
    if workspace.active_merge.is_some() {
        return Err(anyhow::anyhow!("Merge already in progress"));
    };
    if PendingFile::has_any(&mut workspace_db).await? {
        return Err(anyhow::anyhow!("Cannot start a merge while the workspace has pending changes"));
    }
    let login_session = ensure_fresh_session(&workspace.server_url).await?;
    authorize_start_merge(&workspace.server_url, &login_session.access_token).await?;
    let db = open_and_update_db(&workspace.server_url, &login_session.access_token, workspace_dir).await?;

    let Parent::Commit(latest_workspace_commit_id) = &workspace.working_parent else {
        return Err(anyhow::anyhow!("Branch does not exist"));
    };

    Ok((workspace_db, db, workspace.workspace_id, *latest_workspace_commit_id))
}

async fn authorize_start_merge(server_url: &ServerUrl, bearer_token: &str) -> Result<(), anyhow::Error> {
    client()
        .post(server_url.extend(&["api", "v1", "merge", "start"])?.extended_server_url)
        .timeout(REQUEST_TIMEOUT)
        .bearer_auth(bearer_token)
        .send_to_server().await?
        .error_for_status_with_message().await?;
    Ok(())
}

async fn start_merge(workspace_db: &mut toasty::Db, db: &mut toasty::Db, workspace_id: WorkspaceId, to_commit_id: &CommitId, from_commit_id: &CommitId) -> Result<(), anyhow::Error> {
    let (conflicts, clean_files) = db::op::merge::merge(db, to_commit_id, from_commit_id).await?;

    Workspace::update_by_workspace_id(workspace_id)
        .active_merge(toasty::Json(Some(ActiveMerge::ResolvingMerge {
            from_commit_id: *from_commit_id,
            conflicts: toasty::Json(conflicts),
            clean_files: toasty::Json(clean_files),
            merged_files: toasty::Json(vec![]),
        })))
        .exec(workspace_db)
        .await?;

    Ok(())
}

pub async fn apply_merge(workspace_dir: &Path) -> Result<(), anyhow::Error> {
    let mut workspace_db = open_workspace_db(workspace_dir).await?;
    let workspace = get_workspace(&mut workspace_db).await?;
    let (from_commit_id, conflicts, clean_files, merged_files) = match &*workspace.active_merge {
        Some(ActiveMerge::ResolvingMerge { from_commit_id, conflicts, clean_files, merged_files }) => (from_commit_id, conflicts, clean_files, merged_files),
        Some(ActiveMerge::MergeReady { .. }) => return Err(anyhow::anyhow!("Merge has already been applied")),
        None => return Err(anyhow::anyhow!("No active merge")),
    };

    if conflicts.iter().any(|conflict| conflict.resolution.is_none()) {
        return Err(anyhow::anyhow!("All conflicts must be resolved before applying a merge"));
    }

    // A merge starts with nothing pending, and is applied the same way, so the clean files can't overwrite a local change.
    // Changes made while resolving are kept with the resolved conflicts or have to be undone first.
    if PendingFile::has_any(&mut workspace_db).await? {
        return Err(anyhow::anyhow!("Cannot apply a merge while the workspace has pending changes"));
    }

    let mut db = open_db(workspace_dir).await?;

    let Some(working_root) = Ancestry::get_working_root(&mut db, &workspace.working_parent).await? else {
        return Err(anyhow::anyhow!("Workspace has no commit to merge into"));
    };

    // Each clean file joins the resolved conflicts as merged, so the merge commit takes it and changes made on top of it since undo back to it.
    // Everything is looked up before the disk is touched, so a missing file can't leave the merge half written.
    // A resolution keeping the incoming side of a name clash has deleted and merged the workspace's folder already, with
    // what's in it. Where file systems ignore case, a path in it is also one in the incoming folder written in its place.
    let resolved_deletes = merged_files.iter()
        .filter(|merged_file| merged_file.entry().is_none())
        .map(|merged_file| merged_file.path.names())
        .collect::<HashSet<_>>();
    let deleted_paths = clean_files.iter()
        .filter(|clean_file| matches!(clean_file.merge_file_type, MergeFileType::Delete { .. }))
        .map(|clean_file| clean_file.path.names())
        .chain(resolved_deletes.iter().copied())
        .collect::<HashSet<_>>();
    let mut new_merged_files = vec![];
    let mut writes = vec![];
    for clean_file in clean_files.iter() {
        let merged_file_type = match clean_file.merge_file_type {
            MergeFileType::Add { added_file_id } => {
                let entry = get_committed_entry(&mut db, &added_file_id).await?;
                writes.push((clean_file.path.clone(), entry.clone()));
                MergedFileType::Add { added_file_id, entry }
            },
            MergeFileType::Changed { changed_file_id } => {
                let entry = get_committed_entry(&mut db, &changed_file_id).await?;
                writes.push((clean_file.path.clone(), entry.clone()));
                let Some(workspace_ancestry) = Ancestry::get_at_path(&mut db, &working_root, &clean_file.path).await? else {
                    return Err(anyhow::anyhow!("{} not found in the workspace's commit", clean_file.path));
                };
                MergedFileType::Changed { changed_file_id: workspace_ancestry.child_file_id, entry }
            },
            MergeFileType::Delete { delete_file_id } => {
                // Like a folder deleted by hand, everything in a deleted folder is merged as deleted too, so a folder
                // made again at its path doesn't bring back what it held
                if resolved_deletes.iter().any(|deleted_path| clean_file.path.is_at_or_under(deleted_path)) { continue; }
                MergedFileType::Delete { delete_file_id, is_dir: clean_file.is_dir }
            },
        };
        new_merged_files.push(MergedFile {
            path: clean_file.path.clone(),
            merged_file_type,
            resolution: None,
            pre_merge: None,
        });
    }

    // Nothing can be written under a file, so a folder made a file since the merge started (which only the watcher missing
    // it leaves unrecorded) is refused before anything's deleted, unless the merge writes a folder there itself
    let written_paths = writes.iter().map(|(path, _)| path.names()).collect::<HashSet<_>>();
    for (path, _) in &writes {
        if let Some(parent_path) = find_parent_file(workspace_dir, path) && !written_paths.contains(parent_path.names()) {
            return Err(anyhow::anyhow!("{} has been made a file, so undo that before applying the merge", parent_path));
        }
    }

    download_missing_blobs(&workspace.server_url, workspace_dir, writes.iter().map(|(_, entry)| entry)).await?;

    // Delete first, since a path changed to a different kind of entry is deleted before it's rewritten. Ignored files in
    // a deleted folder stay, but what's committed there is merged as deleted with it, so it goes whatever the rules say.
    let mut ignore = Ignore::new(workspace_dir);
    let merged_deletes = merged_files.iter().chain(&new_merged_files)
        .filter(|merged_file| merged_file.entry().is_none())
        .map(|merged_file| merged_file.path.clone())
        .collect::<HashSet<_>>();
    for merged_file in &new_merged_files {
        if merged_file.entry().is_some() { continue; }
        // Gone with the folder it's in
        if merged_file.path.parent_paths().any(|parent_path| deleted_paths.contains(parent_path)) { continue; }
        let absolute_path = workspace_absolute_path(workspace_dir, &merged_file.path);
        // Already gone, which is where it needs to end up anyway, also when what it was in is a file now
        if !exists(&absolute_path)? { continue; }
        delete_file_entry_except_ignored(workspace_dir, &mut ignore, &merged_file.path, &merged_deletes)?;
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

    Workspace::update_by_workspace_id(workspace.workspace_id)
        .active_merge(toasty::Json(Some(ActiveMerge::MergeReady {
            from_commit_id: *from_commit_id,
            merged_files: toasty::Json(merged_files.iter().cloned().chain(new_merged_files).collect()),
        })))
        .exec(&mut workspace_db)
        .await?;

    Ok(())
}

// Paths deleted or renamed away locally. The merge writes to committed paths, so writing under one of these would bring it back.
async fn find_moved_away_paths(db: &mut dyn toasty::Executor, pending_files: &[PendingFile]) -> Result<HashSet<RepoPath>, anyhow::Error> {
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

// A conflict is resolved at its committed path, so neither it nor a folder it's in can have been moved away locally: the
// resolution and the pending changes would both name the committed file. A local delete or edit of the file itself is a
// workspace change the resolution keeps or replaces, and takes back when it's undone. Pending changes under it (where
// the workspace has made the file a folder) aren't kept with it, so they have to be undone first.
async fn ensure_can_resolve(db: &mut dyn toasty::Executor, workspace_dir: &Path, pending_files: &[PendingFile], path: &RepoPath) -> Result<(), anyhow::Error> {
    let moved_away_paths = find_moved_away_paths(db, pending_files).await?;
    if let Some(parent_path) = path.parent_paths().find(|parent_path| moved_away_paths.contains(*parent_path)) {
        return Err(anyhow::anyhow!("{} has been deleted or renamed, so undo that before resolving {}", RepoPath::from(parent_path), path));
    }
    let deleted_here = pending_files.iter().any(|pending_file| pending_file.path == *path && matches!(pending_file.pending_file_type, PendingFileType::Delete { .. }));
    if moved_away_paths.contains(path) && !deleted_here {
        return Err(anyhow::anyhow!("{} has been renamed, so undo that before resolving it", path));
    }
    if pending_files.iter().any(|pending_file| pending_file.path.parent_paths().any(|parent_path| parent_path == path.names())) {
        return Err(anyhow::anyhow!("{} has pending changes in it, so undo them before resolving it", path));
    }
    // Nothing can be written under a file, and a local delete kept under one would be merged as a delete of the file
    // alone. Looked for on disk, as the watcher may not have recorded it yet.
    if let Some(parent_path) = find_parent_file(workspace_dir, path) {
        return Err(anyhow::anyhow!("{} has been made a file, so undo that before resolving {}", parent_path, path));
    }
    Ok(())
}

// A folder `path` is in that's a file on disk. There's at most one, as nothing can be under a file.
fn find_parent_file(workspace_dir: &Path, path: &RepoPath) -> Option<RepoPath> {
    path.parent_paths().find(|parent_path| workspace_absolute_path(workspace_dir, parent_path).is_file()).map(RepoPath::from)
}

// Blobs normally arrive with the db sync, but any the local cache is missing are downloaded before the merge writes files from them.
// The server is only contacted when something's missing, so a merge with everything cached still works offline.
pub(super) async fn download_missing_blobs(server_url: &ServerUrl, workspace_dir: &Path, entries: impl IntoIterator<Item = &FileEntry>) -> Result<(), anyhow::Error> {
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

    let login_session = ensure_fresh_session(server_url).await?;
    download_blobs(server_url, &login_session.access_token, workspace_dir, missing_blob_ids).await
}

pub(super) async fn get_committed_entry(db: &mut dyn toasty::Executor, file_id: &FileId) -> Result<FileEntry, anyhow::Error> {
    let Some(committed_file) = CommittedFile::filter_by_file_id(file_id).first().exec(db).await? else {
        return Err(anyhow::anyhow!("CommittedFile with {:?} not found", file_id));
    };
    Ok(committed_file.entry.0)
}

// The merge tool's result for a conflict, in a temp dir that's removed when this is dropped
pub struct MergeToolOutput {
    path: RepoPath,
    merged_file: PathBuf,
    _temp_dir: TempDir,
}

// Waits for the merge tool to be closed. Only temp files are written, so the workspace can keep changing until the conflict is
// resolved with resolve_conflict_with_merge_tool_output.
pub async fn run_merge_tool(workspace_dir: &Path, path: &RepoPath) -> Result<MergeToolOutput, anyhow::Error> {
    let Some(merge_tool) = LocalConfig::read(&LocalConfig::path())?.merge_tool else {
        return Err(anyhow::anyhow!("No merge tool is set in {}", LocalConfig::path().display()));
    };
    let Some(file_name) = path.name() else {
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
        let Some(conflict) = conflicts.iter().find(|conflict| conflict.path == *path) else {
            return Err(anyhow::anyhow!("No conflict found for {}", path));
        };
        // Its resolution is on disk now, so it would be given to the merge tool as the workspace's side
        if conflict.resolution.is_some() {
            return Err(anyhow::anyhow!("{} has already been resolved, so undo its resolution first", path));
        }
        if let ConflictKind::SameName { workspace_path } = &conflict.kind {
            return Err(same_name_error(path, workspace_path));
        }

        let mut db = open_db(workspace_dir).await?;
        let ((_, workspace_branch_name), _) = get_working_parent_branch_and_commit(&mut db, &workspace.working_parent).await?;
        let incoming_branch_name = match Branch::get_from_commit_id(&mut db, from_commit_id).await? {
            Some(from_branch) => Some(from_branch.branch_id.get_full_branch_name(&mut db).await?),
            None => None,
        };
        // Checked before the merge tool's opened, so the merge isn't done for nothing
        ensure_can_resolve(&mut db, workspace_dir, &pending_files, path).await?;

        // `from` is the workspace's version and `to` the incoming one, see db::op::merge::merge
        let workspace_entry = get_committed_entry(&mut db, &conflict.from).await?;
        let ancestor_entry = match &conflict.ancestor {
            Some(ancestor) => Some(get_committed_entry(&mut db, ancestor).await?),
            None => None,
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
    let sides = ["workspace", "ancestor", "incoming", "merged"].map(|side| temp_dir.path().join(side));
    for side in &sides {
        tokio::fs::create_dir_all(side).await?;
    }
    let [workspace_file, ancestor_file, incoming_file, merged_file] = sides.map(|side| side.join(file_name));

    let blobs_dir = blobs_dir(workspace_dir);
    // Local edits are workspace changes too, so the merge starts from them
    let absolute_path = workspace_absolute_path(workspace_dir, path);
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

    Ok(MergeToolOutput { path: path.clone(), merged_file, _temp_dir: temp_dir })
}

// Which side of a conflict resolve_conflicts keeps. Resolving as merged takes a merge tool's result, so it goes through
// resolve_conflict_with_merge_tool_output instead.
#[derive(Debug, PartialEq, Eq, Clone, Copy)]
pub enum KeepSide {
    Incoming,
    Workspace,
}

impl From<KeepSide> for ConflictResolution {
    fn from(side: KeepSide) -> Self {
        match side {
            KeepSide::Incoming => ConflictResolution::KeepIncoming,
            KeepSide::Workspace => ConflictResolution::KeepWorkspace,
        }
    }
}

// What settles a conflict: one side kept as it is, or the merge tool's result, which is saved only as Merged
#[derive(Clone, Copy)]
enum Resolution<'a> {
    Keep(KeepSide),
    Merged { merged_file: &'a Path },
}

impl From<Resolution<'_>> for ConflictResolution {
    fn from(resolution: Resolution<'_>) -> Self {
        match resolution {
            Resolution::Keep(side) => side.into(),
            Resolution::Merged { .. } => ConflictResolution::Merged,
        }
    }
}

pub async fn resolve_conflict_with_merge_tool_output(workspace_dir: &Path, merge_tool_output: &MergeToolOutput) -> Result<(), anyhow::Error> {
    write_resolution(workspace_dir, &merge_tool_output.path, Resolution::Merged { merged_file: &merge_tool_output.merged_file }).await
}

pub async fn resolve_conflicts(workspace_dir: &Path, paths: &[RepoPath], side: KeepSide) -> Result<(), anyhow::Error> {
    for path in paths {
        write_resolution(workspace_dir, path, Resolution::Keep(side)).await?;
    }
    Ok(())
}

async fn write_resolution(workspace_dir: &Path, path: &RepoPath, resolution: Resolution<'_>) -> Result<(), anyhow::Error> {
    let mut workspace_db = open_workspace_db(workspace_dir).await?;
    let workspace = get_workspace(&mut workspace_db).await?;
    let pending_files = workspace.pending_files().exec(&mut workspace_db).await?;
    let (from_commit_id, mut conflicts, clean_files, mut merged_files) = match workspace.active_merge.0 {
        Some(ActiveMerge::ResolvingMerge { from_commit_id, conflicts, clean_files, merged_files }) => (from_commit_id, conflicts, clean_files, merged_files),
        Some(ActiveMerge::MergeReady { .. }) => return Err(anyhow::anyhow!("Merge has already been applied")),
        None => return Err(anyhow::anyhow!("No active merge")),
    };

    let Some(conflict) = conflicts.iter_mut().find(|conflict| conflict.path == *path) else {
        return Err(anyhow::anyhow!("No conflict found for {}", path));
    };
    if conflict.resolution.is_some() {
        return Err(anyhow::anyhow!("{} has already been resolved, so undo its resolution first", path));
    }
    conflict.resolution = Some(resolution.into());
    // `from` is the workspace's version and `to` the incoming one, see db::op::merge::merge
    let workspace_file_id = conflict.from;

    let mut db = open_db(workspace_dir).await?;
    if let ConflictKind::SameName { workspace_path } = &conflict.kind {
        let workspace_path = workspace_path.clone();
        let incoming_file_id = conflict.to;
        merged_files.extend(write_same_name_resolution(&mut db, workspace_dir, &workspace.server_url, &pending_files, path, &workspace_path, workspace_file_id, incoming_file_id, resolution).await?);
        Workspace::update_by_workspace_id(workspace.workspace_id)
            .active_merge(toasty::Json(Some(ActiveMerge::ResolvingMerge { from_commit_id, conflicts, clean_files, merged_files })))
            .exec(&mut workspace_db)
            .await?;
        return Ok(());
    }
    ensure_can_resolve(&mut db, workspace_dir, &pending_files, path).await?;
    let blob_size = Repository::get_by_repository_id(&mut db, RepositoryId::ONLY).await?.blob_size;
    let blobs_dir = blobs_dir(workspace_dir);
    let absolute_path = workspace_absolute_path(workspace_dir, path);

    let pending_file = pending_files.into_iter().find(|pending_file| pending_file.path == *path);
    let pre_merge = match &pending_file {
        Some(pending_file) => Some(PreMergeFile {
            pending_file_type: pending_file.pending_file_type.clone(),
            is_dir: pending_file.is_dir,
            to_be_committed: pending_file.to_be_committed,
            entry: snapshot_entry(&absolute_path, &blob_size, &blobs_dir)?,
        }),
        None => None,
    };

    // Local edits or a local delete are workspace changes too, so keeping the workspace's version leaves them on disk
    let keep_file_id = match resolution {
        Resolution::Keep(KeepSide::Incoming) => Some(conflict.to),
        Resolution::Keep(KeepSide::Workspace) if pending_file.is_none() => Some(workspace_file_id),
        Resolution::Keep(KeepSide::Workspace) | Resolution::Merged { .. } => None,
    };
    // A file written where the workspace has made a folder replaces the folder, which holds no pending changes (see ensure_can_resolve)
    let replaces_folder = (keep_file_id.is_some() || matches!(resolution, Resolution::Merged { .. })) && absolute_path.is_dir();
    let entry = if let Some(keep_file_id) = keep_file_id {
        let entry = get_committed_entry(&mut db, &keep_file_id).await?;
        download_missing_blobs(&workspace.server_url, workspace_dir, [&entry]).await?;
        if replaces_folder { delete_file_entry(absolute_path.clone()).await?; }
        write_file_entry(absolute_path, blobs_dir, entry.clone()).await?;
        Some(entry)
    } else if let Resolution::Merged { merged_file } = resolution {
        if replaces_folder { delete_file_entry(absolute_path.clone()).await?; }
        create_parent_dir(&absolute_path).await?;
        tokio::fs::copy(merged_file, &absolute_path).await?;
        snapshot_entry(&absolute_path, &blob_size, &blobs_dir)?
    } else {
        pre_merge.as_ref().and_then(|pre_merge| pre_merge.entry.clone())
    };

    // The merge commit takes the resolved file even when it's the same as the workspace's version
    merged_files.push(MergedFile {
        path: path.clone(),
        merged_file_type: match entry {
            Some(entry) => MergedFileType::Changed { changed_file_id: workspace_file_id, entry },
            // The workspace's delete of the conflicted file, kept
            None => MergedFileType::Delete { delete_file_id: workspace_file_id, is_dir: false },
        },
        resolution: Some(resolution.into()),
        pre_merge,
    });

    let mut tx = workspace_db.transaction().await?;

    if let Some(pending_file) = pending_file {
        pending_file.delete().exec(&mut tx).await?;
    }

    Workspace::update_by_workspace_id(workspace.workspace_id)
        .active_merge(toasty::Json(Some(ActiveMerge::ResolvingMerge {
            from_commit_id,
            conflicts,
            clean_files,
            merged_files,
        })))
        .exec(&mut tx)
        .await?;

    tx.commit().await?;

    Ok(())
}

fn same_name_error(path: &RepoPath, workspace_path: &RepoPath) -> anyhow::Error {
    anyhow::anyhow!("{} and {} can't both be kept, as some systems read them as one name, so keep one side", path, workspace_path)
}

// Only one of the two names can be kept. Keeping the incoming side deletes the workspace's file or folder (ignored files
// in it included, which nothing can put back) and writes the incoming one with everything in it, each merged. Keeping the workspace's side leaves the incoming one out of the merge,
// which changes nothing, so merges nothing.
#[allow(clippy::too_many_arguments)]
async fn write_same_name_resolution(db: &mut dyn toasty::Executor, workspace_dir: &Path, server_url: &ServerUrl, pending_files: &[PendingFile], path: &RepoPath, workspace_path: &RepoPath, workspace_file_id: FileId, incoming_file_id: FileId, resolution: Resolution<'_>) -> Result<Vec<MergedFile>, anyhow::Error> {
    match resolution {
        Resolution::Keep(KeepSide::Workspace) => return Ok(vec![]),
        Resolution::Merged { .. } => return Err(same_name_error(path, workspace_path)),
        Resolution::Keep(KeepSide::Incoming) => (),
    }
    let resolution = ConflictResolution::from(resolution);

    // Both paths are in the same folder, so this checks the folders they're in for both
    ensure_can_resolve(db, workspace_dir, pending_files, path).await?;
    // Neither is kept as it is, and the merge only knows the workspace's side as committed
    if let Some(pending_file) = pending_files.iter().find(|pending_file| pending_file.path.is_at_or_under(path) || pending_file.path.is_at_or_under(workspace_path)) {
        return Err(anyhow::anyhow!("{} has a pending change, so undo it before resolving {}", pending_file.path, path));
    }

    let mut writes = vec![(path.clone(), incoming_file_id, get_committed_entry(db, &incoming_file_id).await?)];
    let mut decendents = vec![];
    Ancestry::get_decendents(db, &incoming_file_id, &mut decendents).await?;
    for decendent in decendents {
        let committed_file = decendent.committed_file().exec(db).await?;
        writes.push((committed_file.path, decendent.child_file_id, committed_file.entry.0));
    }
    // A folder before what's in it
    writes.sort_by(|a, b| a.0.cmp(&b.0));
    let workspace_is_dir = get_committed_entry(db, &workspace_file_id).await?.is_dir();
    // Everything in the workspace's folder is merged as deleted with it, as when a folder is deleted by hand
    let mut deletes = vec![(workspace_path.clone(), workspace_file_id, workspace_is_dir)];
    let mut workspace_decendents = vec![];
    Ancestry::get_decendents(db, &workspace_file_id, &mut workspace_decendents).await?;
    for decendent in workspace_decendents {
        let committed_file = decendent.committed_file().exec(db).await?;
        deletes.push((committed_file.path, decendent.child_file_id, committed_file.entry.0.is_dir()));
    }
    download_missing_blobs(server_url, workspace_dir, writes.iter().map(|(_, _, entry)| entry)).await?;

    // Deleted first, as where file systems ignore case the two are one path. Ignored files in a deleted folder go too:
    // where case is kept, a folder left for them would be a new folder of the workspace's name again, bringing the
    // clash back.
    let workspace_side = workspace_absolute_path(workspace_dir, workspace_path);
    if exists(&workspace_side)? {
        delete_file_entry(workspace_side).await?;
    }
    let blobs_dir = blobs_dir(workspace_dir);
    for (path, _, entry) in &writes {
        let absolute_path = workspace_absolute_path(workspace_dir, path);
        if absolute_path.try_exists()? && absolute_path.is_dir() != entry.is_dir() {
            delete_file_entry(absolute_path.clone()).await?;
        }
        write_file_entry(absolute_path, blobs_dir.clone(), entry.clone()).await?;
    }

    let deleted = deletes.into_iter().map(|(path, delete_file_id, is_dir)| MergedFile {
        path,
        merged_file_type: MergedFileType::Delete { delete_file_id, is_dir },
        resolution: Some(resolution),
        pre_merge: None,
    });
    let added = writes.into_iter().map(|(path, added_file_id, entry)| MergedFile {
        path,
        merged_file_type: MergedFileType::Add { added_file_id, entry },
        resolution: Some(resolution),
        pre_merge: None,
    });
    Ok(deleted.chain(added).collect())
}

pub async fn unresolve_conflict(workspace_dir: &Path, path: &RepoPath) -> Result<(), anyhow::Error> {
    let mut workspace_db = open_workspace_db(workspace_dir).await?;
    let workspace = get_workspace(&mut workspace_db).await?;
    let pending_files = workspace.pending_files().exec(&mut workspace_db).await?;
    let (from_commit_id, mut conflicts, clean_files, mut merged_files) = match workspace.active_merge.0 {
        Some(ActiveMerge::ResolvingMerge { from_commit_id, conflicts, clean_files, merged_files }) => (from_commit_id, conflicts, clean_files, merged_files),
        Some(ActiveMerge::MergeReady { .. }) => return Err(anyhow::anyhow!("Merge has already been applied, so it can only be cancelled as a whole")),
        None => return Err(anyhow::anyhow!("No active merge")),
    };

    let Some(conflict) = conflicts.iter_mut().find(|conflict| conflict.path == *path && conflict.resolution.is_some()) else {
        return Err(anyhow::anyhow!("No resolved conflict found for {}", path));
    };
    conflict.resolution = None;
    let reverted = match &conflict.kind {
        ConflictKind::Contents => {
            let Some(index) = merged_files.iter().position(|merged_file| merged_file.path == *path) else {
                return Err(anyhow::anyhow!("{} has no merged file", path));
            };
            vec![merged_files.remove(index)]
        },
        // Nothing, when the workspace's side was kept
        ConflictKind::SameName { workspace_path } => {
            let reverted;
            (reverted, merged_files.0) = std::mem::take(&mut merged_files.0).into_iter()
                .partition(|merged_file| merged_file.path.is_at_or_under(workspace_path) || merged_file.path.is_at_or_under(path));
            reverted
        },
    };

    let restored_pending_files = revert_merged_files(workspace_dir, &workspace.server_url, workspace.workspace_id, &reverted, &pending_files).await?;

    let mut tx = workspace_db.transaction().await?;
    replace_pending_files(&mut tx, &reverted, pending_files, restored_pending_files).await?;
    Workspace::update_by_workspace_id(workspace.workspace_id)
        .active_merge(toasty::Json(Some(ActiveMerge::ResolvingMerge {
            from_commit_id,
            conflicts,
            clean_files,
            merged_files,
        })))
        .exec(&mut tx)
        .await?;
    tx.commit().await?;

    Ok(())
}

pub async fn cancel_merge(workspace_dir: &Path) -> Result<(), anyhow::Error> {
    let mut workspace_db = open_workspace_db(workspace_dir).await?;
    let workspace = get_workspace(&mut workspace_db).await?;
    if workspace.active_merge.is_none() {
        return Err(anyhow::anyhow!("No active merge"));
    };
    let pending_files = workspace.pending_files().exec(&mut workspace_db).await?;
    let merged_files = workspace.merged_files();

    let restored_pending_files = revert_merged_files(workspace_dir, &workspace.server_url, workspace.workspace_id, merged_files, &pending_files).await?;

    let mut tx = workspace_db.transaction().await?;
    replace_pending_files(&mut tx, merged_files, pending_files, restored_pending_files).await?;
    Workspace::update_by_workspace_id(workspace.workspace_id)
        .active_merge(Option::None)
        .exec(&mut tx)
        .await?;
    tx.commit().await?;

    Ok(())
}

async fn revert_merged_files(workspace_dir: &Path, server_url: &ServerUrl, workspace_id: WorkspaceId, merged_files: &[MergedFile], pending_files: &[PendingFile]) -> Result<Vec<PendingFile>, anyhow::Error> {
    if let Some(pending_file) = MergedFile::find_changed_since(merged_files, pending_files) {
        return Err(anyhow::anyhow!("{} has been changed since the merge, so undo that first", pending_file.path));
    }

    let mut db = open_db(workspace_dir).await?;

    let mut writes = vec![];
    let mut restored_pending_files = vec![];
    for merged_file in merged_files {
        match &merged_file.pre_merge {
            Some(pre_merge) => {
                writes.extend(pre_merge.entry.clone().map(|entry| (merged_file.path.clone(), entry)));
                restored_pending_files.push(PendingFile {
                    path: merged_file.path.clone(),
                    pending_file_type: pre_merge.pending_file_type.clone(),
                    is_dir: pre_merge.is_dir,
                    to_be_committed: pre_merge.to_be_committed,
                    workspace_id,
                    workspace: Default::default(),
                });
            },
            None => match merged_file.merged_file_type {
                MergedFileType::Add { .. } => (),
                MergedFileType::Changed { changed_file_id: file_id, .. } | MergedFileType::Delete { delete_file_id: file_id, .. } => {
                    let entry = get_committed_entry(&mut db, &file_id).await?;
                    add_writes(&mut db, &mut writes, merged_file.path.clone(), &file_id, entry).await?;
                },
            },
        }
    }

    download_missing_blobs(server_url, workspace_dir, writes.iter().map(|(_, entry)| entry)).await?;

    let mut merged_paths = merged_files.iter().map(|merged_file| merged_file.path.names()).collect::<Vec<_>>();
    merged_paths.sort_by(|a, b| b.cmp(a));
    // Ignored files in a folder stay, unless something is written in their place. What the merge wrote is tracked, so it
    // goes whatever the rules say.
    let tracked = merged_files.iter().map(|merged_file| merged_file.path.clone()).collect::<HashSet<_>>();
    let mut ignore = Ignore::new(workspace_dir);
    for path in merged_paths {
        let absolute_path = workspace_absolute_path(workspace_dir, path);
        // A merged path under what's now a file (a folder the merge made a file) is already gone with it
        if exists(&absolute_path)? {
            delete_file_entry_except_ignored(workspace_dir, &mut ignore, path, &tracked)?;
        }
    }

    let blobs_dir = blobs_dir(workspace_dir);
    for (path, entry) in writes {
        let absolute_path = workspace_absolute_path(workspace_dir, &path);
        if absolute_path.is_dir() && !entry.is_dir() {
            delete_file_entry(absolute_path.clone()).await?;
        }
        write_file_entry(absolute_path, blobs_dir.clone(), entry).await?;
    }

    Ok(restored_pending_files)
}

async fn replace_pending_files(tx: &mut dyn toasty::Executor, merged_files: &[MergedFile], pending_files: Vec<PendingFile>, restored_pending_files: Vec<PendingFile>) -> Result<(), anyhow::Error> {
    for pending_file in pending_files {
        if is_folder_change(&pending_file) && MergedFile::touches(merged_files, &pending_file.path) {
            pending_file.delete().exec(tx).await?;
        }
    }
    for pending_file in restored_pending_files {
        toasty::create!(PendingFile {
            path: pending_file.path,
            pending_file_type: pending_file.pending_file_type,
            is_dir: pending_file.is_dir,
            to_be_committed: pending_file.to_be_committed,
            workspace_id: pending_file.workspace_id,
        }).exec(tx).await?;
    }
    Ok(())
}
