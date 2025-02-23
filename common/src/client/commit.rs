use std::{collections::{HashMap, HashSet}, path::{Path, PathBuf}};

use bytes::Bytes;
use fastcdc::v2020::StreamCDC;

use crate::{blobs_dir, db::{self, blob::{Blob, BlobId}, blobsize::BlobSize, commit::{Commit, CommitId}, committedfile::CommittedFile, datetime::DateTime, file::{FileEntry, FileId}, manytomany::ancestry::{Ancestry, AncestryId}, onetomany::branchparents::Parent, op::commit::CommitArgsBuilder, repository::{Repository, RepositoryId}}, db_path, get_workspace, localconfig::localconfig::LocalConfig, open_workspace_db, pvcserror::PVCSError, workspace::{manytomany::pendingfile::{PendindFileType, PendingFile}, op::shouldupdatedb::open_and_update_db}, workspace_db_path};

pub async fn commit<'a>(local_config: &LocalConfig, message: String, workspace_dir: &PathBuf) -> Result<(), PVCSError> {    
    let config = LocalConfig::read(&LocalConfig::path())?;
    let Some(user_id) = config.get_active_user_id() else {
        return Err(PVCSError::CommitError("You do not appear to be logged in".to_owned())); 
    };
    
    let workspace_db = open_workspace_db(&workspace_db_path(workspace_dir))?;
    let workspace = get_workspace(&workspace_db)?;
    let bearer_token = local_config.get_session_access_token(&workspace.user_id)?;
    let db = open_and_update_db(&workspace.repository_url, &bearer_token, & db_path(workspace_dir), &blobs_dir(&workspace_dir)).await?;
    let db_r = db.r_transaction()?;
    let workspace_rw = workspace_db.rw_transaction()?;

    let Some(repository) = db_r.get().primary::<Repository>(RepositoryId::default())? else {
        return Err(PVCSError::CommitError("repository does not exist".to_owned()));
    };

    let creation_time = DateTime(chrono::Utc::now());
    
    let new_root_file = CommittedFile {
        file_id: FileId::new(&creation_time),
        entry: FileEntry::Directory,
    };
    let mut new_root_children = HashMap::new();
    
    if let Some(prev_root_file) = &workspace.working_parent {
        match prev_root_file {
            Parent::Branch(branch_id) => todo!(),
            Parent::Commit(commit_id) => {
                let commit = db_r.get().primary::<Commit>(commit_id)?.unwrap();
                db::op::get_all_file_entries(&db_r, &mut new_root_children, &commit.root_file_id, false)?;
            },
        }
    }

    let mut commit_args_builder = CommitArgsBuilder::default()
        .message(message)
        .user_id(user_id)
        .creation_time(creation_time.clone())
        .branch_id(workspace.working_branch_id.clone())
        .parent(workspace.working_parent.clone())
        .root_file_id(new_root_file.file_id.clone());

    commit_args_builder = commit_args_builder.merge(workspace.active_merge.as_ref().map(|active_merge| active_merge.commit_id.clone()));

    let mut new_files = vec![];
    let mut new_ancestries = vec![];
    let mut new_blobs = vec![];

    let workspace_r = workspace_db.r_transaction()?;
    let blobs_dir = &blobs_dir(&workspace_dir);

    let pending_files = PendingFile::get_all(&workspace_r)?;
    let mut parent_file_ids = HashMap::new();

    for pending_file in pending_files {
        let full_path = workspace_dir.join(&pending_file.path);
        if !Path::try_exists(&full_path)? {
            continue;
        }

        // if !pending_file.selected {
        //     continue;
        // }

        match &pending_file.pending_file_type {
            PendindFileType::Add => {
                let file_id = FileId::new(&creation_time);
                
                let entry = if full_path.is_dir() {
                    parent_file_ids.insert(full_path.clone(), file_id);
                    FileEntry::Directory
                } else {
                    let mut file_hashes = Vec::new();
                    for blob in to_blobs(&full_path, &repository.blob_size) {
                        file_hashes.push(blob.blob_id);
                        
                        if Blob::read(&blob.blob_id, blobs_dir).is_none() {
                            new_blobs.push(blob);
                        }
                    }
                    FileEntry::File(file_hashes)
                };

                let parent_file_id = if let Some(parent_path) = full_path.parent() {
                    parent_file_ids.get(parent_path).unwrap_or(&new_root_file.file_id)
                } else {
                    &new_root_file.file_id
                };

                new_ancestries.push(Ancestry {
                    ancestry_id: AncestryId::new(&creation_time),
                    parent_file_id: Some(parent_file_id.clone()),
                    child_file_id: file_id.clone(),
                    path: pending_file.path,            
                });

                new_files.push(CommittedFile { 
                    file_id, 
                    entry,
                }); 
            },
            PendindFileType::Delete => todo!(),
            PendindFileType::Changed => todo!(),
        } 
    }

    // New Root and Children
    new_ancestries.push(Ancestry {
        ancestry_id: AncestryId::new(&creation_time),
        parent_file_id: None,
        path: String::new(),
        child_file_id: new_root_file.file_id.clone(),
    });
    new_files.push(new_root_file.clone());

    for (path, file) in new_root_children {
        new_ancestries.push(Ancestry {
            ancestry_id: AncestryId::new(&creation_time),
            parent_file_id: Some(new_root_file.file_id.clone()),
            path,
            child_file_id: file.file_id,
        });
    }    

    commit_args_builder = commit_args_builder.new_ancestries(new_ancestries.clone());
    commit_args_builder = commit_args_builder.new_blobs(new_blobs);
    commit_args_builder = commit_args_builder.new_files(new_files);

    let token = local_config.get_active_session_access_token()?;
    let commit_id = match reqwest::Client::new()
        .post(workspace.repository_url.join("commit")?)
        .bearer_auth(&token)
        .multipart(commit_args_builder.build()?.to_form())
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
    for pending_file in PendingFile::get_all(&workspace_r)? {
        workspace_rw.remove(pending_file)?;
    }    
    let mut new_workspace = workspace.clone();
    new_workspace.pending_comment = String::new();
    new_workspace.active_merge = None;
    new_workspace.working_parent = Some(Parent::Commit(commit_id));
    workspace_rw.update(workspace, new_workspace)?;
    workspace_rw.commit()?;

    Ok(())
}

fn to_blobs(path: &PathBuf, blob_size: &BlobSize) -> Vec<Blob> {
    let source = std::fs::File::open(path).unwrap();    
    let mut blobs = vec![];
    for result in StreamCDC::new(source, blob_size.min, blob_size.average, blob_size.max) {
        let chunk = &result.unwrap().data[..];
        blobs.push(Blob {
            blob_id: BlobId::new(chunk),
            bytes: Bytes::copy_from_slice(chunk),
        });
    }

    blobs
}
