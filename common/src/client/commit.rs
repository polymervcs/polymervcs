use std::{path::{Path, PathBuf}, str::FromStr};

use bytes::Bytes;
use fastcdc::v2020::StreamCDC;
use native_db::Builder;
use uuid::Uuid;

use crate::{db::{blob::{Blob, BlobId}, blobsize::BlobSize, commit::CommitId, committedfile::CommittedFile, datetime::DateTime, file::FileEntry, manytomany::ancestries::{Ancestries, AncestriesId}, onetomany::branchparents::Parent, op::commit::CommitArgsBuilder, repository::{Repository, RepositoryId}, user::UserId, MODELS}, localconfig::localconfig::LocalConfig, pvcserror::PVCSError, workspace::{manytomany::workingancestries::WorkingAncestries, op::{downloaddb::download_db, reset::reset_working_ancestries, shouldupdatedb::should_update_db}, workspace::{Workspace, WorkspaceId}, WORKSPACE_MODELS}};

pub async fn commit<'a>(local_config: &LocalConfig, message: String, working_dir: &PathBuf, db_path: &PathBuf, workspace_db_path: &PathBuf, blobs_dir: &PathBuf) -> Result<(), PVCSError> {
    let workspace_db = Builder::new().open(&WORKSPACE_MODELS, workspace_db_path)?;            
    let workspace_r = workspace_db.r_transaction()?;
    
    let Some(workspace) = workspace_r.get().primary::<Workspace>(WorkspaceId::default())? else {
        return Err(PVCSError::CommitError("Active workspace does not exist".to_owned()));
    };
    
    if let Some(active_merge) = &workspace.active_merge {
        if active_merge.conflicts.len() > 0 {
            return Err(PVCSError::CommitError("Commit has an active merge with conflicts.".to_owned()));
        }
    }

    let bearer_token = local_config.get_session_access_token(&workspace.repository)?;
    let server_url = &workspace.repository.get_server_url(&bearer_token).await?;

    let db = if should_update_db(&server_url, &bearer_token, &workspace_db, &db_path).await? {
        download_db(&server_url, &bearer_token, &db_path, &blobs_dir).await?
    } else {
        Builder::new().open(&MODELS, db_path)?
    };
    let db_r = db.r_transaction()?;

    let Some(repository) = db_r.get().primary::<Repository>(RepositoryId::default())? else {
        return Err(PVCSError::CommitError("repository does not exist".to_owned()));
    };
    
    let config = LocalConfig::read(&LocalConfig::path())?;
    let Some((_, last_session)) = config.last_session else {
        return Err(PVCSError::CommitError("You do not appear to be logged in".to_owned())); 
    };

    let creation_time = DateTime(chrono::Utc::now());
    let mut commit_args_builder = CommitArgsBuilder::default()
        .message(message)
        .user_id(UserId(Uuid::from_str(&last_session.user.id).unwrap()))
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
    
    for working_ancestry in workspace_r.scan().primary::<WorkingAncestries>()?.all()? {
        let working_ancestry = working_ancestry.unwrap();
        let full_path = working_dir.join(working_ancestry.path.clone());
        if !Path::try_exists(&full_path)? {
            continue;
        }
        
        let entry = if full_path.is_file() {
            let mut file_hashes = Vec::new();
            for blob in to_blobs(&full_path, &repository.blob_size) {
                file_hashes.push(blob.blob_id);
                
                if Blob::read(blobs_dir, &blob.blob_id).is_none() {
                    new_blobs.push(blob);
                }                
            }
            FileEntry::File(file_hashes)
        } else if full_path.is_dir() {
            FileEntry::Directory
        } else {
            panic!("Neither readable file nor directory");
        };

        new_ancestries.push(Ancestries {
            ancestries_id: AncestriesId::new(&creation_time),
            parent_file_id: working_ancestry.parent_file_id,
            file_id: working_ancestry.file_id.clone(),
            root_file_id: workspace.root_file_id,
            path: working_ancestry.path.clone(),            
        });

        new_files.push(CommittedFile { 
            file_id: working_ancestry.file_id.clone(), 
            entry,
        });    
    }

    commit_args_builder = commit_args_builder.new_ancestries(new_ancestries.clone());
    commit_args_builder = commit_args_builder.new_blobs(new_blobs);
    commit_args_builder = commit_args_builder.new_files(new_files);

    let token = local_config.get_last_session_access_token()?;
    let commit_url = workspace.repository.get_server_url(&token).await?.join("commit")?; 
    let commit_id = reqwest::Client::new()
        .post(commit_url)
        .bearer_auth(&token)
        .multipart(commit_args_builder.build()?.to_form())
        .send().await?
        .error_for_status().map_err(|err| PVCSError::ReqwestError(err))?
        .json::<CommitId>().await?;

    let workspace_rw = workspace_db.rw_transaction()?;
    reset_working_ancestries(&workspace_rw, &DateTime(chrono::Utc::now()))?;
    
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
