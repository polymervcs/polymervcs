use std::path::{Path, PathBuf};

use bytes::Bytes;
use fastcdc::v2020::StreamCDC;

use crate::{blobs_dir, db::{blob::{Blob, BlobId}, blobsize::BlobSize, commit::CommitId, committedfile::CommittedFile, datetime::DateTime, file::{FileEntry, FileId}, manytomany::ancestries::{Ancestries, AncestriesId}, onetomany::branchparents::Parent, op::commit::CommitArgsBuilder, repository::{Repository, RepositoryId}}, db_path, get_workspace, localconfig::localconfig::LocalConfig, open_db, open_workspace_db, pvcserror::PVCSError, workspace::{manytomany::pendingfile::{PendindFileType, PendingFile}, op::{downloaddb::download_db, shouldupdatedb::should_update_db}}, workspace_db_path};

pub async fn commit<'a>(local_config: &LocalConfig, message: String, workspace_dir: &PathBuf) -> Result<(), PVCSError> {    
    let db_path = db_path(workspace_dir);
    let workspace_db_path = workspace_db_path(workspace_dir);
    let blobs_dir = blobs_dir(&workspace_dir);

    let db = open_db(&db_path)?;
    let workspace_db = open_workspace_db(&workspace_db_path)?;
    let workspace = get_workspace(&workspace_db)?;
    let bearer_token = local_config.get_session_access_token(&workspace.user_id)?;
    let db = if should_update_db(&workspace.repository_url, &bearer_token, &db).await? {
        download_db(&workspace.repository_url, &bearer_token, &db_path, &blobs_dir).await?
    } else {
        db
    };
    let db_r = db.r_transaction()?;

    let Some(repository) = db_r.get().primary::<Repository>(RepositoryId::default())? else {
        return Err(PVCSError::CommitError("repository does not exist".to_owned()));
    };
    
    let config = LocalConfig::read(&LocalConfig::path())?;
    let Some(user_id) = config.get_active_user_id() else {
        return Err(PVCSError::CommitError("You do not appear to be logged in".to_owned())); 
    };

    let creation_time = DateTime(chrono::Utc::now());
    let mut commit_args_builder = CommitArgsBuilder::default()
        .message(message)
        .user_id(user_id)
        .creation_time(creation_time.clone())
        .branch_id(workspace.working_branch_id.clone())
        .parent(workspace.working_parent.clone())
        .root_file_id(workspace.root_file_id.clone());

    commit_args_builder = commit_args_builder.merge(match &workspace.active_merge {
        Some(active_merge) => Some(active_merge.commit_id),
        None => None
    });

    let mut new_files = vec![];
    let mut new_ancestries = vec![];
    let mut new_blobs = vec![];
    
    let workspace_r = workspace_db.r_transaction()?;
    for pending_file in workspace_r.scan().primary::<PendingFile>()?.all()?.filter_map(|p| p.ok()) {
        let full_path = workspace_dir.join(&pending_file.path);
        if !Path::try_exists(&full_path)? {
            continue;
        }

        match &pending_file.pending_file_type {
            PendindFileType::Add => {
                let entry = if full_path.is_file() {
                    let mut file_hashes = Vec::new();
                    for blob in to_blobs(&full_path, &repository.blob_size) {
                        file_hashes.push(blob.blob_id);
                        
                        if Blob::read(&blobs_dir, &blob.blob_id).is_none() {
                            new_blobs.push(blob);
                        }                
                    }
                    FileEntry::File(file_hashes)
                } else if full_path.is_dir() {
                    FileEntry::Directory
                } else {
                    panic!("Neither readable file nor directory");
                };

                let file_id = FileId::new(&creation_time);

                new_ancestries.push(Ancestries {
                    ancestries_id: AncestriesId::new(&creation_time),
                    parent_file_id: None,
                    file_id: file_id.clone(),
                    root_file_id: workspace.root_file_id,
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

    commit_args_builder = commit_args_builder.new_ancestries(new_ancestries.clone());
    commit_args_builder = commit_args_builder.new_blobs(new_blobs);
    commit_args_builder = commit_args_builder.new_files(new_files);

    let token = local_config.get_active_session_access_token()?;
    let commit_id = reqwest::Client::new()
        .post(workspace.repository_url.join("commit")?)
        .bearer_auth(&token)
        .multipart(commit_args_builder.build()?.to_form())
        .send().await?
        .error_for_status().map_err(|err| PVCSError::ReqwestError(err))?
        .json::<CommitId>().await?;

    let workspace_rw = workspace_db.rw_transaction()?;
    for pending_file in workspace_r.scan().primary::<PendingFile>()?.all()?.filter_map(|p| p.ok()) {
        workspace_rw.remove(pending_file)?;
    }    
    let mut new_workspace = workspace.clone();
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
