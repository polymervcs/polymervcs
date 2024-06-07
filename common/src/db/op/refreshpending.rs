use std::{collections::HashSet, env, fs, path::{Path, PathBuf}};

use chrono::{DateTime, Utc};
use filetime::FileTime;
use native_db::{transaction::RwTransaction, Database, DatabaseBuilder};

use crate::{db::{commit::Commit, file::FileId, manytomany::workingancestries::{WorkingAncestries, WorkingAncestriesId, WorkingAncestriesKey}, workspace::{Workspace, WorkspaceId}}, vcerror::VCError};

use super::open::open;

pub fn refresh_pending() -> Result<(), VCError> {
    let db_path = env::current_dir()?.join("vc.db");
    if !db_path.try_exists()? {
        return Err(VCError::CommitError("A version control repo does not seem to exist at in this directory".to_owned()));
    }

    let mut builder = DatabaseBuilder::new();
    let db = open(&db_path, &mut builder)?;

    refresh_pending_with_db(&db)
}

pub fn refresh_pending_with_db(db: &Database) -> Result<(), VCError> {
    let r = db.r_transaction()?;
    let now = Utc::now();
    
    let Some(workspace) = r.get().primary::<Workspace>( WorkspaceId::default().0)? else {
        return Err(VCError::CommitError("Active workspace does not exist".to_owned()));
    };

    let working_commit_time = match workspace.working_commit_id {
        Some(working_commit_id) => {
            match r.get().primary::<Commit>(working_commit_id.0)? {
                Some(commit) => Some(commit.creation_time),
                None => None,
            }
        },
        None => None
    };

    // Recursively look for WorkingFile that are no longer present
    let mut old_working = Vec::<WorkingAncestries>::new();
    for working in db.r_transaction()?.scan().primary::<WorkingAncestries>()?.all() {
        let path = env::current_dir()?.join(&working.path);
        if !path.exists() {
            old_working.push(working);
        }
    }
    let rw = db.rw_transaction()?;
    for old in old_working {
        rw.remove(old)?;
    }
    rw.commit()?;

    // Recursively look for files/folders that are not in WorkingFiles
    //  or have been updated based on time/size/content changes
    let mut pending_children = HashSet::<PathBuf>::new();
    match working_commit_time {
        Some(working_commit_time) => {
            collect_newer_children(&mut pending_children, working_commit_time, &env::current_dir()?, &env::current_dir()?)?;
        },
        None => { // brand new repo, everything found is new
            collect_all_children(&mut pending_children, &env::current_dir()?)?;
        },
    }

    pending_children.remove(&PathBuf::from("vc.db"));
    let mut pending_children = pending_children.into_iter().collect::<Vec<_>>();
    pending_children.sort_unstable();

    let rw = db.rw_transaction()?;
    update_ancestries(&rw, &pending_children, now)?;           
    rw.commit()?;

    Ok(())
}

fn collect_newer_children(set: &mut HashSet::<PathBuf>, working_commit_time: DateTime<Utc>, root_path: &PathBuf, current_path: &PathBuf) -> Result<(), VCError> {
    for path in fs::read_dir(current_path)? {
        let path = path?.path();
        let meta = fs::metadata(&path)?;
        if meta.is_dir() {
            return collect_newer_children(set, working_commit_time, &root_path, &path);
        }

        let last_write_time = FileTime::from_last_modification_time(&meta);
        let last_write_time = DateTime::from_timestamp(last_write_time.seconds(), last_write_time.nanoseconds()).unwrap();
        if last_write_time > working_commit_time {
            let relative_path = path.strip_prefix(root_path).unwrap().to_path_buf();
            set.insert(relative_path.to_path_buf());

            collect_pending_parents(set, root_path, &path);       
        }
    }

    Ok(())
}

fn collect_all_children(set: &mut HashSet::<PathBuf>, full_path: &PathBuf) -> Result<(), VCError> {
    for child_full_path in fs::read_dir(&full_path)? {
        
        let child_full_path = child_full_path?.path();
        if child_full_path.is_dir() {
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

fn update_ancestries(rw: &RwTransaction, sorted_paths: &Vec::<PathBuf>, now: DateTime<Utc>) -> Result<(), VCError> {
    for relative_path in sorted_paths {
        match rw.get().secondary::<WorkingAncestries>(WorkingAncestriesKey::get_secondary_key_path, relative_path.to_str())? {
            Some(working_ancestry) => {
                let mut new = working_ancestry.clone();
                new.last_write_time = now;
                rw.update(working_ancestry, new)?;
            },
            None => {
                let parent_file_id = match relative_path.parent() {
                    Some(parent_path) => match rw.get().secondary::<WorkingAncestries>(WorkingAncestriesKey::get_secondary_key_path, parent_path.to_str())? {
                        Some(parent) => Some(parent.file_id),
                        None => None,
                    },
                    None => None,
                };

                rw.insert(WorkingAncestries {
                    working_ancestries_id: WorkingAncestriesId::new(now),
                    parent_file_id,
                    path: relative_path.to_str().unwrap().to_owned(),
                    file_id: FileId::new(now),
                    last_write_time: now,
                })?;
            },
        };
    }

    Ok(())
}
