use std::{collections::HashSet, ffi::OsStr, fs, path::PathBuf};

use filetime::FileTime;
use path_slash::PathBufExt;

use crate::{db::{commit::Commit, manytomany::ancestry::Ancestry, onetomany::branchparents::Parent}, get_workspace, open_db, open_workspace_db, pvcserror::PVCSError, workspace::manytomany::pendingfile::PendingFile, workspace_absolute_path, PVCS_ROOT_DIR};

use super::{addfile::add_file, changefile::change_file, deletefile::delete_file};

pub async fn get_pending_files(workspace_dir: &PathBuf) -> Result<Vec<PendingFile>, PVCSError> {
    let mut workspace_db = open_workspace_db(workspace_dir).await?;
    Ok(get_workspace(&mut workspace_db).await?.pending_files().exec(&mut workspace_db).await?)
}

pub async fn update_pending_file_selection(workspace_dir: &PathBuf, selected: bool, path: String) -> Result<(), PVCSError> {
    let mut workspace_db = open_workspace_db(workspace_dir).await?;
    PendingFile::update_by_file_path(path).selected(selected).exec(&mut workspace_db).await?;

    Ok(())
}

pub async fn update_pending_file_selections(workspace_dir: &PathBuf, selected: bool, paths: Vec<String>) -> Result<(), PVCSError> {
    let mut workspace_db = open_workspace_db(workspace_dir).await?;
    let mut tx = workspace_db.transaction().await?;
    for path in paths {
        PendingFile::update_by_file_path(path).selected(selected).exec(&mut tx).await?;
    }
    tx.commit().await?;

    Ok(())
}

pub async fn refresh_pending(workspace_dir: &PathBuf) -> Result<(), PVCSError> {
    let mut workspace_db = open_workspace_db(workspace_dir).await?;
    let workspace = get_workspace(&mut workspace_db).await?;
    let mut db = open_db(workspace_dir).await?;

    let mut disk_paths = HashSet::new();
    collect_all_children(&mut disk_paths, workspace_dir, workspace_dir)?;

    let working_commit = match workspace.working_parent.0 {
        Parent::Branch(branch_id) => branch_id.get_parent_commit(&mut db).await?,
        Parent::Commit(commit_id) => Commit::filter_by_commit_id(&commit_id).first().exec(&mut db).await?,
    };

    let mut committed_paths = HashSet::new();
    if let Some(commit) = &working_commit {
        let mut decendents = vec![];
        Ancestry::get_decendents(&mut db, &commit.root_file_id, &mut decendents, true).await?;
        for ancestry in decendents {
            let path = ancestry.file_path().exec(&mut db).await?;
            committed_paths.insert(PathBuf::from(path.file_path));
        }
    }

    let added: HashSet<PathBuf> = disk_paths.difference(&committed_paths).cloned().collect();
    for path in &added {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() && added.contains(parent) {
                continue;
            }
        }

        let relative_path = path.to_slash_lossy().to_string();
        let absolute_path = workspace_absolute_path(workspace_dir, &relative_path);
        add_file(workspace_dir, &absolute_path, relative_path).await?;
    }

    for path in committed_paths.difference(&disk_paths) {
        let absolute_path = workspace_absolute_path(workspace_dir, &path.to_slash_lossy().to_string());
        delete_file(workspace_dir, &absolute_path).await?;
    }

    if let Some(commit) = &working_commit {
        for path in disk_paths.intersection(&committed_paths) {
            let absolute_path = workspace_absolute_path(workspace_dir, &path.to_slash_lossy().to_string());
            let meta = fs::metadata(&absolute_path)?;
            if meta.is_dir() {
                continue;
            }

            let modified_time = FileTime::from_last_modification_time(&meta);
            let modified_time = jiff::Timestamp::new(modified_time.seconds(), modified_time.nanoseconds() as i32).unwrap();
            if modified_time > commit.creation_time {
                change_file(workspace_dir, &absolute_path).await?;
            }
        }
    }

    Ok(())
}

fn collect_all_children(set: &mut HashSet<PathBuf>, root_path: &PathBuf, current_path: &PathBuf) -> Result<(), PVCSError> {
    for entry in fs::read_dir(current_path)? {
        let path = entry?.path();

        if path.is_dir() {
            if path.file_name().unwrap() == OsStr::new(PVCS_ROOT_DIR) {
                continue;
            }

            set.insert(path.strip_prefix(root_path).unwrap().to_path_buf());
            collect_all_children(set, root_path, &path)?;
            continue;
        }

        set.insert(path.strip_prefix(root_path).unwrap().to_path_buf());
    }

    Ok(())
}
