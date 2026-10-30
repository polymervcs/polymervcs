use std::path::{Path, PathBuf};

use crate::{blobs_dir, client::merge::{download_missing_blobs, get_committed_entry}, db::file::FileEntry, get_working_parent_branch_and_commit, get_workspace, localconfig::{difftool::DiffToolFiles, localconfig::LocalConfig}, open_db, open_workspace_db, workspace::{manytomany::pendingfile::{PendingFile, PendingFileType}, mergedfile::{MergedFile, MergedPath}}, workspace_absolute_path, write_file_entry};

pub async fn open_diff_tool(workspace_dir: &PathBuf, paths: &[String]) -> Result<(), anyhow::Error> {
    let Some(diff_tool) = LocalConfig::read(&LocalConfig::path())?.diff_tool else {
        return Err(anyhow::anyhow!("No diff tool is set. Choose one in Settings."));
    };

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
        let Some(new_file_name) = Path::new(path).file_name() else {
            return Err(anyhow::anyhow!("{} has no file name", path));
        };

        let base_entry = match pending_file.pending_file_type {
            PendingFileType::Add => None,
            PendingFileType::Changed { changed_file_id: file_id } | PendingFileType::Delete { delete_file_id: file_id } => match MergedFile::get(workspace.merged_files(), path) {
                MergedPath::Merged(MergedFile { entry: Some(entry), .. }) => Some(entry.clone()),
                _ => Some(get_committed_entry(&mut db, &file_id).await?),
            },
            PendingFileType::Renamed { renamed_file_id: file_id } | PendingFileType::RenamedAndChanged { renamed_and_changed_file_id: file_id } => Some(get_committed_entry(&mut db, &file_id).await?),
        };
        download_missing_blobs(&workspace.server_url, workspace_dir, &base_entry).await?;

        let old_path = PendingFile::unrename(&mut db, path, &renames).await?;
        let Some(old_file_name) = Path::new(&old_path).file_name() else {
            return Err(anyhow::anyhow!("{} has no file name", old_path));
        };
        let old_title = match base_entry {
            Some(_) => format!("{} (committed, {})", old_path, branch_name),
            None => format!("{} (not committed)", old_path),
        };

        let temp_dir = tempfile::Builder::new().prefix("pvcs-diff-").tempdir()?;
        let old_file = temp_dir.path().join("old").join(old_file_name);
        tokio::fs::create_dir_all(old_file.parent().unwrap()).await?;
        match base_entry {
            Some(entry @ FileEntry::File(_)) => write_file_entry(old_file.clone(), blobs_dir(workspace_dir), entry).await?,
            Some(FileEntry::Directory) | None => tokio::fs::write(&old_file, []).await?,
        }

        let absolute_path = workspace_absolute_path(workspace_dir, path);
        let (new_file, new_title) = if absolute_path.is_file() {
            (absolute_path, format!("{} (workspace)", path))
        } else {
            let new_file = temp_dir.path().join("new").join(new_file_name);
            tokio::fs::create_dir_all(new_file.parent().unwrap()).await?;
            tokio::fs::write(&new_file, []).await?;
            (new_file, format!("{} (deleted)", path))
        };

        let mut child = diff_tool.open(&DiffToolFiles { old: &old_file, old_title: &old_title, new: &new_file, new_title: &new_title })?;
        tokio::spawn(async move {
            let _ = child.wait().await;
            drop(temp_dir);
        });
    }

    Ok(())
}
