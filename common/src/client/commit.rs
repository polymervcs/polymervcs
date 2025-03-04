use std::{collections::HashMap, path::{Path, PathBuf}};

use bytes::Bytes;
use fastcdc::v2020::StreamCDC;
use native_db::transaction::RTransaction;
use relative_path::RelativePathBuf;

use crate::{db::{blob::{Blob, BlobId}, blobsize::BlobSize, commit::{Commit, CommitId}, committedfile::CommittedFile, datetime::DateTime, file::{FileEntry, FileId}, manytomany::ancestry::{Ancestry, AncestryId}, onetomany::branchparents::Parent, op::commit::CommitArgsBuilder, repository::{Repository, RepositoryId}}, get_workspace, localconfig::localconfig::LocalConfig, open_workspace_db, pvcserror::PVCSError, workspace::{manytomany::pendingfile::{PendindFileType, PendingFile}, op::shouldupdatedb::open_and_update_db}, workspace_blobs_dir, workspace_db_path, workspace_workspace_db_path};

pub async fn commit<'a>(local_config: &LocalConfig, message: String, workspace_dir: &RelativePathBuf) -> Result<(), PVCSError> {    
    let config = LocalConfig::read(&LocalConfig::path())?;
    let Some(user_id) = config.get_active_user_id() else {
        return Err(PVCSError::CommitError("You do not appear to be logged in".to_owned())); 
    };
    
    let workspace_db = open_workspace_db(&workspace_workspace_db_path(workspace_dir))?;
    let workspace = get_workspace(&workspace_db)?;
    let bearer_token = local_config.get_session_access_token(&workspace.user_id)?;
    let db = open_and_update_db(&workspace.repository_url, &bearer_token, & workspace_db_path(workspace_dir), &workspace_blobs_dir(&workspace_dir)).await?;
    let db_r = db.r_transaction()?;
    let workspace_rw = workspace_db.rw_transaction()?;

    let Some(repository) = db_r.get().primary::<Repository>(RepositoryId::default())? else {
        return Err(PVCSError::CommitError("repository does not exist".to_owned()));
    };

    let mut new_committed_files = vec![];
    let mut new_ancestries = HashMap::new();
    let mut new_blobs = vec![];

    let creation_time = DateTime(chrono::Utc::now());
    
    let root_ancestry = create_new_root(&creation_time, &mut new_ancestries, &mut new_committed_files);
    if let Some(working_parent) = &workspace.working_parent {
        match working_parent {
            Parent::Branch(branch_id) => todo!(),
            Parent::Commit(commit_id) => {
                let commit = Commit::get(&db_r, commit_id)?.unwrap();
                copy_children(&db_r, &creation_time, &commit.root_file_id, &root_ancestry.child_file_id, &mut new_ancestries)?;
            },
        }
    }

    let mut commit_args_builder = CommitArgsBuilder::default()
        .message(message)
        .user_id(user_id)
        .creation_time(creation_time.clone())
        .branch_id(workspace.working_branch_id.clone())
        .parent(workspace.working_parent.clone())
        .root_file_id(root_ancestry.child_file_id.clone());

    commit_args_builder = commit_args_builder.merge(workspace.active_merge.as_ref().map(|active_merge| active_merge.commit_id.clone()));
    
    let workspace_r = workspace_db.r_transaction()?;
    let blobs_dir = &workspace_blobs_dir(workspace_dir);

    let pending_files = PendingFile::get_all_r(&workspace_r)?;
    let mut parent_file_ids = HashMap::new();

    for pending_file in pending_files {
        let full_path = workspace_dir.join(&pending_file.path).to_path("");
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

                // FIX
                let parent_file_id = if let Some(parent_path) = full_path.parent() {
                    parent_file_ids.get(parent_path).unwrap_or(&root_ancestry.child_file_id)
                } else {
                    &root_ancestry.child_file_id
                };

                new_ancestries.insert(pending_file.path.clone(), Ancestry {
                    ancestry_id: AncestryId::new(&creation_time),
                    parent_file_id: Some(parent_file_id.clone()),
                    child_file_id: file_id.clone(),
                    path: pending_file.path,            
                });

                new_committed_files.push(CommittedFile { 
                    file_id, 
                    entry,
                }); 
            },
            PendindFileType::Changed(prev_file_id) => {
                let Some(prev_root_file) = &workspace.working_parent else {
                    continue;
                };

                let entry = if full_path.is_dir() {
                    continue;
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

                let mut ancestor_paths = PathBuf::from(pending_file.path).ancestors()
                    .map(|p| p.to_path_buf().to_str().unwrap().to_owned())
                    .collect::<Vec<_>>();
                ancestor_paths.reverse();

                for ancestor_path in ancestor_paths {
                    let Some(ancestry)= new_ancestries.get(&ancestor_path) else {
                        continue;
                    };
                    
                    let Some(old_parent_file_id)= ancestry.parent_file_id else {
                        continue;
                    };
                    
                    let new_parent_file_id = FileId::new(&creation_time);
                    copy_children(&db_r, &creation_time, &old_parent_file_id, &new_parent_file_id, &mut new_ancestries)?;
                }

                // Create new parent file entry (if not root)
                // Add all children from old parent to new parent
                // Replace old child with this one
                // Recursively walk up parent hierarchy doing above steps                


                

                //get_committed_file_and_ancestry(&db_r, &file_id)
            },
            PendindFileType::Delete(prev_file_id) => todo!()
        } 
    }   

    commit_args_builder = commit_args_builder.new_ancestries(new_ancestries.values().cloned().collect::<Vec<_>>());
    commit_args_builder = commit_args_builder.new_blobs(new_blobs);
    commit_args_builder = commit_args_builder.new_files(new_committed_files);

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
    for pending_file in PendingFile::get_all_r(&workspace_r)? {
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

fn create_new_root(creation_time: &DateTime, new_ancestries: &mut HashMap<String, Ancestry>, new_committed_files: &mut Vec<CommittedFile>) -> Ancestry{
    let file_id = FileId::new(creation_time);
    
    let new_root = Ancestry {
        ancestry_id: AncestryId::new(&creation_time),
        parent_file_id: None,
        path: String::new(),
        child_file_id: file_id,
    };

    new_ancestries.insert(String::new(), new_root.clone());
    new_committed_files.push(CommittedFile {
        file_id,
        entry: FileEntry::Directory,
    });

    new_root
}

fn copy_children(db_r: &RTransaction, creation_time: &DateTime, old_parent_id: &FileId, new_parent_id: &FileId, new_ancestries: &mut HashMap<String, Ancestry>) -> Result<(), PVCSError> {
    let mut file_entries = HashMap::new();
    old_parent_id.get_all_file_entries(db_r, &mut file_entries, false)?;

    for (path, committed_file) in file_entries {
        new_ancestries.insert(path.clone(), Ancestry {
            ancestry_id: AncestryId::new(creation_time),
            parent_file_id: Some(new_parent_id.clone()),
            child_file_id: committed_file.file_id,
            path,
        });
    }

    Ok(())
}