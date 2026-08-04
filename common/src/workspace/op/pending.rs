use std::{collections::HashSet, ffi::OsStr, fs, path::PathBuf};

use filetime::FileTime;

use crate::{get_workspace, open_workspace_db, pvcserror::PVCSError, workspace::manytomany::pendingfile::PendingFile};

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

fn collect_newer_children(set: &mut HashSet::<PathBuf>, working_commit_time: jiff::Timestamp, root_path: &PathBuf, current_path: &PathBuf) -> Result<(), PVCSError> {
    for path in fs::read_dir(current_path)? {
        let path = path?.path();
        let meta = fs::metadata(&path)?;
        if meta.is_dir() {
            if path.file_name().unwrap() == OsStr::new(".pvcs") {
                continue;
            }

            return collect_newer_children(set, working_commit_time, &root_path, &path);
        }

        let last_write_time = FileTime::from_last_modification_time(&meta);
        let last_write_time = jiff::Timestamp::new(last_write_time.seconds(), last_write_time.nanoseconds() as i32).unwrap();
        if last_write_time > working_commit_time {
            let relative_path = path.strip_prefix(root_path).unwrap().to_path_buf();
            set.insert(relative_path.to_path_buf());

            collect_pending_parents(set, root_path, &path);
        }
    }

    Ok(())
}

fn collect_all_children(set: &mut HashSet::<PathBuf>, full_path: &PathBuf) -> Result<(), PVCSError> {
    for child_full_path in fs::read_dir(&full_path)? {

        let child_full_path = child_full_path?.path();
        if child_full_path.is_dir() {
            if child_full_path.file_name().unwrap() == OsStr::new(".pvcs") {
                continue;
            }

            return collect_all_children(set, &child_full_path);
        }

        let relative_path = child_full_path.strip_prefix(full_path).unwrap();
        set.insert(relative_path.to_path_buf());
    }

    Ok(())
}

fn collect_pending_parents(set: &mut HashSet::<PathBuf>, root_path: &PathBuf, full_path: &PathBuf) {
    let Some(parent_full_path) = full_path.parent() else {
        return;
    };

    let parent_full_path = parent_full_path.to_path_buf();
    if &parent_full_path != root_path {
        return collect_pending_parents(set, &root_path, &parent_full_path);
    }

    let relative_path = parent_full_path.strip_prefix(root_path).unwrap().to_path_buf();
    set.insert(relative_path);
}
