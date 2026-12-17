use std::path::{Path, PathBuf};

use tempfile::TempDir;

use crate::{client::{findcommits::find_commit_changes, merge::{download_missing_blobs, get_committed_entry}}, db::{commit::{Commit, CommitId}, file::FileEntry, manytomany::ancestry::Ancestry, onetomany::branchparents::Parent}, get_working_parent_branch_and_commit, get_workspace, localconfig::{difftool::{DiffTool, DiffToolFiles}, localconfig::LocalConfig}, open_db, open_workspace_db, paths::{RepoPath, blobs_dir, workspace_absolute_path, write_file_entry}, workspace::{manytomany::pendingfile::{PendingFile, PendingFileType}, mergedfile::{MergedFile, MergedFileType, MergedPath}}};

#[derive(Debug, Clone, Copy, PartialEq)]
pub enum DiffBase {
    Committed,
    MergeResolution,
}

pub async fn open_diff_tool(workspace_dir: &Path, paths: &[RepoPath], base: DiffBase) -> Result<(), anyhow::Error> {
    let diff_tool = read_diff_tool()?;

    let mut workspace_db = open_workspace_db(workspace_dir).await?;
    let workspace = get_workspace(&mut workspace_db).await?;
    let all_pending_files = workspace.pending_files().exec(&mut workspace_db).await?;
    let mut db = open_db(workspace_dir).await?;
    let ((_, branch_name), _) = get_working_parent_branch_and_commit(&mut db, &workspace.working_parent).await?;
    let renames = PendingFile::renames(&all_pending_files);

    let mut pending_files = vec![];
    for path in paths {
        let Some(pending_file) = all_pending_files.iter().find(|pending_file| pending_file.path == *path) else {
            return Err(anyhow::anyhow!("No pending change found for {}", path));
        };
        if !pending_file.is_dir { pending_files.push(pending_file); }
    }
    if pending_files.is_empty() {
        return Err(anyhow::anyhow!("Folders can't be diffed"));
    }

    for pending_file in pending_files {
        let path = &pending_file.path;
        let Some(new_file_name) = path.name() else {
            return Err(anyhow::anyhow!("{} has no file name", path));
        };

        let old_path = PendingFile::unrename(&mut db, path, &renames).await?;
        let Some(old_file_name) = old_path.name() else {
            return Err(anyhow::anyhow!("{} has no file name", old_path));
        };

        let merged_path = MergedFile::get(workspace.merged_files(), path);
        let (base_entry, old_title) = match base {
            DiffBase::Committed => {
                let entry = match (&pending_file.pending_file_type, merged_path) {
                    (PendingFileType::Renamed { renamed_file_id: file_id } | PendingFileType::RenamedAndChanged { renamed_and_changed_file_id: file_id }, _) => Some(get_committed_entry(&mut db, file_id).await?),
                    // A change on top of a merged file takes the merged file's id, which for an added file isn't in the working commit
                    (_, MergedPath::Merged(merged_file)) => get_working_entry(&mut db, merged_file).await?,
                    (PendingFileType::Add, _) => None,
                    (PendingFileType::Changed { changed_file_id: file_id } | PendingFileType::Delete { delete_file_id: file_id }, _) => Some(get_committed_entry(&mut db, file_id).await?),
                };
                let title = match entry {
                    Some(_) => format!("{} (committed, {})", old_path, branch_name),
                    None => format!("{} (not committed)", old_path),
                };
                (entry, title)
            },
            DiffBase::MergeResolution => {
                let MergedPath::Merged(merged_file) = merged_path else {
                    return Err(anyhow::anyhow!("No merge resolution found for {}", path));
                };
                let title = match merged_file.entry() {
                    Some(_) => format!("{} (merge resolution)", path),
                    None => format!("{} (deleted by merge)", path),
                };
                (merged_file.entry().cloned(), title)
            },
        };
        download_missing_blobs(&workspace.server_url, workspace_dir, &base_entry).await?;

        let temp_dir = tempfile::Builder::new().prefix("pvcs-diff-").tempdir()?;
        let old_file = write_diff_side(temp_dir.path(), "old", old_file_name, blobs_dir(workspace_dir), base_entry).await?;

        let absolute_path = workspace_absolute_path(workspace_dir, path);
        let (new_file, new_title) = if absolute_path.is_file() {
            (absolute_path, format!("{} (workspace)", path))
        } else {
            (write_diff_side(temp_dir.path(), "new", new_file_name, blobs_dir(workspace_dir), None).await?, format!("{} (deleted)", path))
        };

        open_and_keep_temp_dir(&diff_tool, &DiffToolFiles { old: &old_file, old_title: &old_title, new: &new_file, new_title: &new_title }, temp_dir)?;
    }

    Ok(())
}

pub async fn open_merged_diff_tool(workspace_dir: &Path, paths: &[RepoPath]) -> Result<(), anyhow::Error> {
    let diff_tool = read_diff_tool()?;

    let mut workspace_db = open_workspace_db(workspace_dir).await?;
    let workspace = get_workspace(&mut workspace_db).await?;
    let mut db = open_db(workspace_dir).await?;
    let ((_, branch_name), _) = get_working_parent_branch_and_commit(&mut db, &workspace.working_parent).await?;

    let mut merged_files = vec![];
    for path in paths {
        let Some(merged_file) = workspace.merged_files().iter().find(|merged_file| merged_file.path == *path) else {
            return Err(anyhow::anyhow!("No merged file found for {}", path));
        };
        if !merged_file.is_dir() { merged_files.push(merged_file); }
    }
    if merged_files.is_empty() {
        return Err(anyhow::anyhow!("Folders can't be diffed"));
    }

    for merged_file in merged_files {
        let path = &merged_file.path;
        let Some(file_name) = path.name() else {
            return Err(anyhow::anyhow!("{} has no file name", path));
        };

        let working_entry = get_working_entry(&mut db, merged_file).await?;
        download_missing_blobs(&workspace.server_url, workspace_dir, working_entry.iter().chain(merged_file.entry())).await?;

        let old_title = match working_entry {
            Some(_) => format!("{} (committed, {})", path, branch_name),
            None => format!("{} (not in {})", path, branch_name),
        };
        let new_title = match merged_file.entry() {
            Some(_) => format!("{} (merged)", path),
            None => format!("{} (deleted)", path),
        };

        let temp_dir = tempfile::Builder::new().prefix("pvcs-diff-").tempdir()?;
        let old_file = write_diff_side(temp_dir.path(), "old", file_name, blobs_dir(workspace_dir), working_entry).await?;
        let new_file = write_diff_side(temp_dir.path(), "new", file_name, blobs_dir(workspace_dir), merged_file.entry().cloned()).await?;

        open_and_keep_temp_dir(&diff_tool, &DiffToolFiles { old: &old_file, old_title: &old_title, new: &new_file, new_title: &new_title }, temp_dir)?;
    }

    Ok(())
}

// Diffs each path in the commit to how it was in the commit's parent, following renames. A first commit is diffed to nothing.
pub async fn open_commit_diff_tool(workspace_dir: &Path, commit_id: &CommitId, paths: &[RepoPath]) -> Result<(), anyhow::Error> {
    let diff_tool = read_diff_tool()?;

    let mut workspace_db = open_workspace_db(workspace_dir).await?;
    let workspace = get_workspace(&mut workspace_db).await?;
    let changes = find_commit_changes(workspace_dir, commit_id).await?;
    let mut db = open_db(workspace_dir).await?;

    let Some(commit) = Commit::filter_by_commit_id(commit_id).first().exec(&mut db).await? else {
        return Err(anyhow::anyhow!("Commit {} not found", commit_id));
    };
    let root = Ancestry::get_working_root(&mut db, &Parent::Commit(*commit_id)).await?;
    let commit_label = get_commit_label(&mut db, commit_id).await?;
    let (parent_root, parent_label) = match commit.parent_commit_id {
        Some(parent_commit_id) => (Ancestry::get_working_root(&mut db, &Parent::Commit(parent_commit_id)).await?, Some(get_commit_label(&mut db, &parent_commit_id).await?)),
        None => (None, None),
    };

    let mut files = vec![];
    for path in paths {
        let new_entry = get_entry_at(&mut db, root.as_ref(), path).await?;
        let old_path = match new_entry {
            Some(_) => changes.old_path(path),
            None => path.clone(),
        };
        let old_entry = get_entry_at(&mut db, parent_root.as_ref(), &old_path).await?;
        match new_entry.as_ref().or(old_entry.as_ref()) {
            None => return Err(anyhow::anyhow!("{} is in neither commit {} nor its parent", path, commit_id)),
            Some(entry) if entry.is_dir() => continue,
            Some(_) => files.push((path, old_path, old_entry, new_entry)),
        }
    }
    if files.is_empty() {
        return Err(anyhow::anyhow!("Folders can't be diffed"));
    }

    for (path, old_path, old_entry, new_entry) in files {
        let Some(new_file_name) = path.name() else {
            return Err(anyhow::anyhow!("{} has no file name", path));
        };
        let Some(old_file_name) = old_path.name() else {
            return Err(anyhow::anyhow!("{} has no file name", old_path));
        };

        download_missing_blobs(&workspace.server_url, workspace_dir, old_entry.iter().chain(&new_entry)).await?;

        let old_title = match (&old_entry, &parent_label) {
            (Some(FileEntry::File(_)), Some(parent_label)) => format!("{} ({})", old_path, parent_label),
            (_, Some(parent_label)) => format!("{} (not in {})", old_path, parent_label),
            (_, None) => format!("{} (before {})", old_path, commit_label),
        };
        let new_title = match &new_entry {
            Some(FileEntry::File(_)) => format!("{} ({})", path, commit_label),
            _ => format!("{} (deleted in {})", path, commit_label),
        };

        let temp_dir = tempfile::Builder::new().prefix("pvcs-diff-").tempdir()?;
        let old_file = write_diff_side(temp_dir.path(), "old", old_file_name, blobs_dir(workspace_dir), old_entry).await?;
        let new_file = write_diff_side(temp_dir.path(), "new", new_file_name, blobs_dir(workspace_dir), new_entry).await?;

        open_and_keep_temp_dir(&diff_tool, &DiffToolFiles { old: &old_file, old_title: &old_title, new: &new_file, new_title: &new_title }, temp_dir)?;
    }

    Ok(())
}

async fn get_commit_label(db: &mut dyn toasty::Executor, commit_id: &CommitId) -> Result<String, anyhow::Error> {
    match CommitId::get_branch(db, commit_id).await? {
        Some(branch) => Ok(format!("commit {}, {}", commit_id, branch.branch_id.get_full_branch_name(db).await?)),
        None => Ok(format!("commit {}", commit_id)),
    }
}

async fn get_entry_at(db: &mut dyn toasty::Executor, root: Option<&Ancestry>, path: &[String]) -> Result<Option<FileEntry>, anyhow::Error> {
    let Some(root) = root else { return Ok(None) };
    match Ancestry::get_at_path(db, root, path).await? {
        Some(ancestry) => Ok(Some(get_committed_entry(db, &ancestry.child_file_id).await?)),
        None => Ok(None),
    }
}

async fn get_working_entry(db: &mut dyn toasty::Executor, merged_file: &MergedFile) -> Result<Option<FileEntry>, anyhow::Error> {
    match merged_file.merged_file_type {
        MergedFileType::Add { .. } => Ok(None),
        MergedFileType::Changed { changed_file_id: file_id, .. } | MergedFileType::Delete { delete_file_id: file_id, .. } => Ok(Some(get_committed_entry(db, &file_id).await?)),
    }
}

fn read_diff_tool() -> Result<DiffTool, anyhow::Error> {
    LocalConfig::read(&LocalConfig::path())?.diff_tool.ok_or_else(|| anyhow::anyhow!("No diff tool is set. Choose one in Settings."))
}

async fn write_diff_side(temp_dir: &Path, side: &str, file_name: &str, blobs_dir: PathBuf, entry: Option<FileEntry>) -> Result<PathBuf, anyhow::Error> {
    let side_dir = temp_dir.join(side);
    tokio::fs::create_dir_all(&side_dir).await?;
    let file = side_dir.join(file_name);
    match entry {
        Some(entry @ FileEntry::File(_)) => write_file_entry(file.clone(), blobs_dir, entry).await?,
        Some(FileEntry::Directory) | None => tokio::fs::write(&file, []).await?,
    }
    Ok(file)
}

fn open_and_keep_temp_dir(diff_tool: &DiffTool, files: &DiffToolFiles<'_>, temp_dir: TempDir) -> Result<(), anyhow::Error> {
    let mut child = diff_tool.open(files)?;
    tokio::spawn(async move {
        if let Err(err) = child.wait().await {
            dioxus::prelude::warn!("Failed to wait for the diff tool to close: {err}");
        }
        drop(temp_dir);
    });
    Ok(())
}
