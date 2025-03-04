use std::{collections::HashSet, ffi::OsStr, fs, path::PathBuf};

use filetime::FileTime;
use native_db::transaction::RwTransaction;
use relative_path::RelativePathBuf;

use crate::{db::datetime::DateTime, get_workspace, open_workspace_db, pvcserror::PVCSError, workspace::manytomany::pendingfile::{PendingFile, PendingFileKey}, workspace_workspace_db_path};


pub async fn get_pending_files(workspace_dir: &RelativePathBuf) -> Result<Vec<PendingFile>, PVCSError> {
    let workspace_db = open_workspace_db(&workspace_workspace_db_path(workspace_dir))?;
    let workspace_db_r = workspace_db.r_transaction()?;
    Ok(PendingFile::get_all_r(&workspace_db_r)?)
}

pub async fn update_pending_file_selection(workspace_dir: &RelativePathBuf, selected: bool, path: String) -> Result<(), PVCSError> {
    let workspace_db = open_workspace_db(&workspace_workspace_db_path(workspace_dir))?;
    let rw = workspace_db.rw_transaction()?;
    if let Some(old) = rw.get().secondary::<PendingFile>(PendingFileKey::path, path)? {
        let mut updated = old.clone();
        updated.selected = selected;
        rw.update(old, updated)?;
        rw.commit()?;
    }

    Ok(())
}

pub async fn get_pending_comment(workspace_dir: &RelativePathBuf) -> Result<String, PVCSError> {
    let workspace_db = open_workspace_db(&workspace_workspace_db_path(workspace_dir))?;
    Ok(get_workspace(&workspace_db)?.pending_comment)        
}

pub async fn update_pending_comment(workspace_dir: &RelativePathBuf, new_comment: String) -> Result<String, PVCSError> {
    let workspace_db = open_workspace_db(&workspace_workspace_db_path(workspace_dir))?;
    let old = get_workspace(&workspace_db)?;
    let mut new = old.clone();
    new.pending_comment = new_comment.clone();
    let rw = workspace_db.rw_transaction()?;
    rw.update(old, new)?;
    rw.commit()?;
    Ok(new_comment)        
}

pub async fn refresh_pending(session_token: &String, db_path: &RelativePathBuf, workspace_db_path: &RelativePathBuf, blobs_dir: &RelativePathBuf) -> Result<(), PVCSError> {
    // let (workspace_db, workspace) = open_workspace(workspace_db_path)?;
    
    // let db = if should_update_db(&workspace.repository_url, &session_token, &workspace_db, &db_path).await? {
    //     download_db(&workspace.repository_url, &session_token, &db_path, &blobs_dir).await?
    // } else {
    //     Builder::new().open(&MODELS, db_path)?
    // };
    
    // // TODO: cleanup nesting
    // let working_commit_time = match workspace.working_parent {
    //     None => None,
    //     Some(working_parent) => match working_parent {
    //         Parent::Branch(_) => None,
    //         Parent::Commit(commit_id) => match db.r_transaction()?.get().primary::<Commit>(commit_id)? {
    //             None => None,
    //             Some(commit) => Some(commit.creation_time),
    //         }
    //     }
    // };

    // // Recursively look for WorkingFile that are no longer present
    // let mut old_working = Vec::<WorkingAncestries>::new();
    // for working in workspace_db.r_transaction()?.scan().primary::<WorkingAncestries>()?.all()?.filter_map(|w| w.ok()) {
    //     let path = env::current_dir()?.join(&working.path);
    //     if !path.exists() {
    //         old_working.push(working);
    //     }
    // }
    // let rw = db.rw_transaction()?;
    // for old in old_working {
    //     rw.remove(old)?;
    // }
    // rw.commit()?;

    // // Recursively look for files/folders that are not in WorkingFiles
    // //  or have been updated based on time/size/content changes
    // let mut pending_children = HashSet::<PathBuf>::new();
    // match working_commit_time {
    //     Some(working_commit_time) => {
    //         collect_newer_children(&mut pending_children, working_commit_time, &env::current_dir()?, &env::current_dir()?)?;
    //     },
    //     None => { // brand new repo, everything found is new
    //         collect_all_children(&mut pending_children, &env::current_dir()?)?;
    //     },
    // }

    // //TODO: remove or ignore pvcs folder properly
    // let mut pending_children = pending_children.into_iter().collect::<Vec<_>>();
    // pending_children.sort_unstable();

    // let rw = workspace_db.rw_transaction()?;
    // update_ancestries(&rw, &pending_children, DateTime(chrono::Utc::now()))?;           
    // rw.commit()?;

    Ok(())
}

fn collect_newer_children(set: &mut HashSet::<RelativePathBuf>, working_commit_time: DateTime, root_path: &RelativePathBuf, current_path: &RelativePathBuf) -> Result<(), PVCSError> {
    for path_buf in fs::read_dir(current_path.to_path(""))? {
        let path_buf = path_buf?.path();
        let path = RelativePathBuf::from_path(&path_buf)?;
        let meta = fs::metadata(&path_buf)?;
        if meta.is_dir() {
            if path.file_name().unwrap() == OsStr::new(".pvcs") {
                continue;
            }

            return collect_newer_children(set, working_commit_time, &root_path, &path);
        }

        let last_write_time = FileTime::from_last_modification_time(&meta);
        let last_write_time = chrono::DateTime::from_timestamp(last_write_time.seconds(), last_write_time.nanoseconds()).unwrap();
        if last_write_time > working_commit_time.0 {
            let relative_path = path.strip_prefix(root_path).unwrap().normalize();
            set.insert(relative_path);

            collect_pending_parents(set, root_path, &path);       
        }
    }

    Ok(())
}

fn collect_all_children(set: &mut HashSet::<RelativePathBuf>, full_path: &RelativePathBuf) -> Result<(), PVCSError> {
    for child_full_path_buf in fs::read_dir(&full_path.to_path(""))? {
        
        let child_full_path_buf = child_full_path_buf?.path();
        let child_full_path = RelativePathBuf::from_path(&child_full_path_buf)?;

        if child_full_path_buf.is_dir() {
            if child_full_path.file_name().unwrap() == OsStr::new(".pvcs") {
                continue;
            }

            return collect_all_children(set, &child_full_path);
        }

        let relative_path = child_full_path.strip_prefix(full_path).unwrap().normalize();
        set.insert(relative_path);
    }

    Ok(())
}

fn collect_pending_parents(set: &mut HashSet::<RelativePathBuf>, root_path: &RelativePathBuf, full_path: &RelativePathBuf) {
    let Some(parent_full_path) = full_path.parent() else {
        return;
    };
    
    let parent_full_path = parent_full_path.to_relative_path_buf();
    if &parent_full_path != root_path {
        return collect_pending_parents(set, &root_path, &parent_full_path);
    }    

    let relative_path = parent_full_path.strip_prefix(root_path).unwrap().normalize();
    set.insert(relative_path);
}

pub fn update_ancestries(rw: &RwTransaction, sorted_paths: &Vec::<RelativePathBuf>, now: DateTime) -> Result<(), PVCSError> {
    // for relative_path in sorted_paths {
    //     match rw.get().secondary::<WorkingAncestries>(WorkingAncestriesKey::path, relative_path.to_str())? {
    //         Some(working_ancestry) => {
    //             let mut new = working_ancestry.clone();
    //             new.last_write_time = now.clone();
    //             rw.update(working_ancestry, new)?;
    //         },
    //         None => {
    //             let parent_file_id = match relative_path.parent() {
    //                 Some(parent_path) => match rw.get().secondary::<WorkingAncestries>(WorkingAncestriesKey::path, parent_path.to_str())? {
    //                     Some(parent) => Some(parent.file_id),
    //                     None => None,
    //                 },
    //                 None => None,
    //             };

    //             rw.insert(WorkingAncestries {
    //                 working_ancestries_id: WorkingAncestriesId::new(&now),
    //                 parent_file_id,
    //                 path: relative_path.to_str().unwrap().to_owned(),
    //                 file_id: FileId::new(&now),
    //                 last_write_time: now.clone(),
    //             })?;
    //         },
    //     };
    // }

    Ok(())
}

