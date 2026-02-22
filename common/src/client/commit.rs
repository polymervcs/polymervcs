use std::{collections::{HashMap, HashSet}, path::PathBuf};

use fastcdc::v2020::StreamCDC;
use native_db::transaction::RTransaction;
use reqwest::multipart::{Form, Part};

use crate::{client::createworkspace::extend_repo_url, db::{blob::{Blob, BlobId}, blobsize::BlobSize, commit::{Commit, CommitId}, committedfile::CommittedFile, datetime::DateTime, file::{FileEntry, FileId}, manytomany::ancestry::{Ancestry, AncestryId}, onetomany::branchparents::Parent, op::commit::{COMMIT_ARGS_CREATION_TIME, COMMIT_ARGS_MERGE, COMMIT_ARGS_MESSAGE, COMMIT_ARGS_NEW_ANCESTRIES, COMMIT_ARGS_NEW_BLOBS, COMMIT_ARGS_NEW_FILES, COMMIT_ARGS_NEW_PATHS, COMMIT_ARGS_PARENT, COMMIT_ARGS_ROOT_FILE_ID, COMMIT_ARGS_USER_ID}, path::Path, repository::{Repository, RepositoryId}}, full_path, get_workspace_from_rw, localconfig::localconfig::LocalConfig, open_workspace_db, pvcserror::PVCSError, workspace::{manytomany::pendingfile::{PendindFileType, PendingFile}, op::{downloaddb::download_db, shouldupdatedb::open_and_update_db}}};

pub async fn commit<'a>(local_config: &LocalConfig, message: String, workspace_dir: &PathBuf) -> Result<CommitId, PVCSError> {    
    let config = LocalConfig::read(&LocalConfig::path())?;
    let Some(user_id) = config.get_active_user_id() else {
        return Err(PVCSError::CommitError("You do not appear to be logged in".to_owned())); 
    };

    let workspace_db = open_workspace_db(workspace_dir)?;
    let workspace_db_rw = workspace_db.rw_transaction()?;
    let workspace_r = workspace_db.r_transaction()?;
    let workspace = get_workspace_from_rw(&workspace_db_rw)?;
    let bearer_token = local_config.get_session_access_token(&workspace.user_id)?;
    let db = open_and_update_db(&workspace.repository_url, &bearer_token, workspace_dir).await?;
    let db_r = db.r_transaction()?;

    let Some(repository) = db_r.get().primary::<Repository>(RepositoryId::default())? else {
        return Err(PVCSError::CommitError("repository does not exist".to_owned()));
    };

    let mut new_committed_files = vec![];
    let mut new_ancestries = HashMap::new();
    let mut new_paths = HashMap::new();
    let mut new_blobs = HashSet::new();

    let creation_time = DateTime(chrono::Utc::now());
    
    let new_root_file_id = create_new_root(&creation_time, &mut new_ancestries, &mut new_committed_files, &mut new_paths);

    let pending_files = PendingFile::get_all_r(&workspace_r)?;

    // Build up initial new ancestries
    for pending_file in &pending_files {
        // Assume we're adding new ancestries sorted by path in alphabetical order
        // Therefore new dirs will be added before any of their children
        let parent_path = String::from(PathBuf::from(&pending_file.path).parent().unwrap().to_string_lossy());
        let parent_ancestry = new_ancestries.get_mut(&parent_path).expect("Parent Ancestry does not exist yet");
        let parent_file_id = parent_ancestry.child_file_id.clone();
        new_ancestries.insert(pending_file.path.clone(), Ancestry {
            ancrestry_id: AncestryId::new(&creation_time),
            parent_file_id: Some(parent_file_id),
            child_file_id: FileId::new(&creation_time),
        });
        new_paths.insert(pending_file.path.clone(), Path {
            file_id: parent_file_id,
            path: pending_file.path.clone(),
        });
    }

    // Add previous children to all new directories
    match &workspace.working_parent {
        Parent::Branch(branch_id) => {
            if let Some(parent_commit) = branch_id.get_parent_commit(&db_r)? {
                let parent_commit_root = Ancestry::get_child(&db_r, &parent_commit.root_file_id)?.unwrap();
                let copied_prev_children = copy_prev_children(&db_r, &creation_time, &parent_commit_root.child_file_id, &new_root_file_id)?;
                println!("copied children: {:?}", copied_prev_children);
                new_ancestries.extend(copied_prev_children);
            }
        },
        Parent::Commit(commit_id) => {
            let Some(commit) = Commit::get(&db_r, commit_id)? else {
                return Err(PVCSError::CommitError(format!("Commit {:?} does not exist", &commit_id)));
            };
            let commit_root = Ancestry::get_child(&db_r, &commit.root_file_id)?.unwrap();
            let copied_prev_children = copy_prev_children(&db_r, &creation_time, &commit_root.child_file_id, &new_root_file_id)?;
            println!("copied children: {:?}", copied_prev_children);
            new_ancestries.extend(copied_prev_children);
        },
    }

    // Create new committed files & paths, and remove deleted ancestries
    for pending_file in &pending_files {
        let file_id = new_ancestries.get(&pending_file.path).unwrap().child_file_id;
        let pending_file_path = pending_file.path.clone();

        match pending_file.pending_file_type {
            PendindFileType::Add => {
                new_committed_files.push(CommittedFile { 
                    file_id,
                    entry: create_file_entry(&full_path(workspace_dir, &pending_file_path), &repository.blob_size, &mut new_blobs),
                });
                new_paths.insert(pending_file_path.clone(), Path {
                    file_id,
                    path: pending_file_path,
                });
            },
            PendindFileType::Changed(_) => {
                new_committed_files.push(CommittedFile { 
                    file_id, 
                    entry: create_file_entry(&full_path(workspace_dir, &pending_file_path), &repository.blob_size, &mut new_blobs),
                });
                new_paths.insert(pending_file_path.clone(), Path {
                    file_id,
                    path: pending_file_path,
                });
            },
            PendindFileType::Delete(_) => {
                new_ancestries.remove(&pending_file_path);
                new_paths.remove(&pending_file_path);
            }
            PendindFileType::Renamed(_) => {
                new_committed_files.push(CommittedFile { 
                    file_id, 
                    entry: create_file_entry(&full_path(workspace_dir, &pending_file_path), &repository.blob_size, &mut new_blobs),
                });
                new_paths.insert(pending_file_path.clone(), Path {
                    file_id,
                    path: pending_file_path,
                });
            },
            PendindFileType::RenamedAndChanged(_) => {
                new_committed_files.push(CommittedFile { 
                    file_id, 
                    entry: create_file_entry(&full_path(workspace_dir, &pending_file_path), &repository.blob_size, &mut new_blobs),
                });
                new_paths.insert(pending_file_path.clone(), Path {
                    file_id,
                    path: pending_file_path,
                });
            },
        } 
    }   

    let url = workspace.repository_url.clone();

    let mut form = Form::new();
    form = form.part(COMMIT_ARGS_MESSAGE, Part::text(message));
    form = form.part(COMMIT_ARGS_USER_ID, Part::text(serde_json::to_string(&user_id).unwrap()));
    form = form.part(COMMIT_ARGS_CREATION_TIME, Part::text(serde_json::to_string(&creation_time).unwrap()));
    form = form.part(COMMIT_ARGS_PARENT, Part::text(serde_json::to_string(&workspace.working_parent).unwrap()));
    form = form.part(COMMIT_ARGS_MERGE, Part::text(serde_json::to_string(&workspace.active_merge.as_ref().map(|active_merge| active_merge.commit_id.clone())).unwrap()));
    form = form.part(COMMIT_ARGS_ROOT_FILE_ID, Part::text(serde_json::to_string(&new_root_file_id).unwrap()));

    for new_blob in &new_blobs {
        form = form.part(COMMIT_ARGS_NEW_BLOBS, Part::text(serde_json::to_string(&new_blob).unwrap()));
    };

    for new_ancestry in &new_ancestries {
        form = form.part(COMMIT_ARGS_NEW_ANCESTRIES, Part::text(serde_json::to_string(&new_ancestry.1).unwrap()));
    };

    for new_path in &new_paths {
        form = form.part(COMMIT_ARGS_NEW_PATHS, Part::text(serde_json::to_string(&new_path.1).unwrap()));
    };

    for new_committed_file in &new_committed_files {
        form = form.part(COMMIT_ARGS_NEW_FILES, Part::text(serde_json::to_string(new_committed_file).unwrap()));
    };
    let form = form;
    

    let commit_url = extend_repo_url(&url, &["commit"]);
    tracing::debug!("commit(): commit_url: {commit_url}");

    let token = local_config.get_active_session_access_token()?;
    let commit_id = match reqwest::Client::new()
        .post(commit_url)
        .bearer_auth(&token)
        .multipart(form)
        .send().await?
        .error_for_status().map_err(|err| PVCSError::ReqwestError(err))?
        .json::<CommitId>().await {
            Ok(commit_id) => commit_id,
            Err(err) => {
                eprintln!("{:?}", err);
                return Err(PVCSError::ReqwestError(err));
            },
        };

    // Clean up workspace
    tracing::debug!("cleaning up workspace");
    for pending_file in PendingFile::get_all_r(&workspace_r)? {
        workspace_db_rw.remove(pending_file)?;
    }    
    let mut new_workspace = workspace.clone();
    new_workspace.active_merge = None;
    new_workspace.working_parent = Parent::Commit(commit_id);
    workspace_db_rw.update(workspace, new_workspace)?;
    workspace_db_rw.commit()?;

    download_db(&url, &token, workspace_dir).await?;

    Ok(commit_id)
}

fn copy_prev_children(db_r: &RTransaction, creation_time: &DateTime, prev_file_id: &FileId, new_file_id: &FileId) -> Result<HashMap<String, Ancestry>, PVCSError>{
    let mut children = Ancestry::get_children(&db_r, &prev_file_id)?;
    for child in children.iter_mut() {
        child.ancrestry_id = AncestryId::new(creation_time);
        child.parent_file_id = Some(new_file_id.clone());
    }
    
    let mut children_lookup = HashMap::with_capacity(children.len());
    for child in children {
        let Some(path) = Path::get(db_r, &child.child_file_id)? else {
            return Err(PVCSError::PathError(format!("Path with {:?} not found", &child.child_file_id)));
        };
        children_lookup.insert(path.path, child);
    }
    Ok(children_lookup)
}

fn create_file_entry(full_path: &PathBuf, blob_size: &BlobSize, new_blobs: &mut HashSet<Blob>) -> FileEntry {
    if full_path.is_dir() {
        FileEntry::Directory
    } else {
        let mut file_hashes = Vec::new();
        for blob in to_blobs(&full_path, blob_size) {
            file_hashes.push(blob.blob_id);
            new_blobs.insert(blob);
        }
        FileEntry::File(file_hashes)
    }
}

fn to_blobs(path: &PathBuf, blob_size: &BlobSize) -> Vec<Blob> {
    let source = std::fs::File::open(path).unwrap();    
    let mut blobs = vec![];
    for result in StreamCDC::new(source, blob_size.min, blob_size.average, blob_size.max) {
        let chunk = &result.unwrap().data[..];
        blobs.push(Blob {
            blob_id: BlobId::new(chunk),
            bytes: chunk.into(),
        });
    }

    blobs
}

fn create_new_root(
    creation_time: &DateTime,
    new_ancestries: &mut HashMap<String, Ancestry>,
    new_committed_files: &mut Vec<CommittedFile>,
    new_paths: &mut HashMap<String, Path>,
) -> FileId {
    let file_id = FileId::new(creation_time);
    let path = String::new();

    new_ancestries.insert(path.clone(), Ancestry {
        ancrestry_id: AncestryId::new(creation_time),
        parent_file_id: None,
        child_file_id: file_id,
    });
    new_committed_files.push(CommittedFile { file_id, entry: FileEntry::Directory, });
    new_paths.insert(path.clone(), Path { file_id, path, });

    file_id
}
