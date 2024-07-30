use std::path::{Path, PathBuf};

use bytes::Bytes;
use chrono::Utc;
use fastcdc::v2020::StreamCDC;
use native_db::{Database, ToInput};
use reqwest::multipart::Part;

use crate::{db::{blob::{Blob, BlobId}, blobsize::BlobSize, committedfile::CommittedFile, file::FileEntry, manytomany::ancestries::{Ancestries, AncestriesId}, repository::{Repository, RepositoryId}}, localconfig::cookiestore::cookie_store, pvcserror::PVCSError, workspace::{manytomany::workingancestries::WorkingAncestries, workspace::{Workspace, WorkspaceId}}};

pub async fn commit<'a>(message: String, working_dir: &PathBuf, blob_path: &PathBuf, db: &Database<'a>, workspace_db: &Database<'a>) -> Result<(), PVCSError> {
    // FIXME
    //let (db, workspace_db) = update_db(&db_path, &workspace_path, &blobs_dir).await?; 
    
    // let Some(workspace) = workspace_db.r_transaction()?.get().primary::<Workspace>( WorkspaceId::default())? else {
    //     return Err(PVCSError::CommitError("Active workspace does not exist".to_owned()));
    // };
    
    // let Some(repository) = db.r_transaction()?.get().primary::<Repository>(RepositoryId::default())? else {
    //     return Err(PVCSError::FindError("Active workspace does not exist".to_owned()));
    // };

    // let mut new_files = vec![];
    // let mut new_ancestries = vec![];
    // let mut new_blobs = vec![];
    
    // let creation_time = Utc::now();

    // for working_ancestry in workspace_db.r_transaction()?.scan().primary::<WorkingAncestries>()?.all() {
    //     let working_ancestry = working_ancestry.unwrap();
    //     let full_path = working_dir.join(working_ancestry.path.clone());
    //     if !Path::try_exists(&full_path)? {
    //         continue;
    //     }
        
    //     let entry = if full_path.is_file() {
    //         let mut file_hashes = Vec::new();
    //         for blob in to_blobs(&full_path, &repository.blob_size) {
    //             file_hashes.push(blob.blob_id);
                
    //             if Blob::read(blob_path, &blob.blob_id).is_none() {
    //                 new_blobs.push(blob);
    //             }                
    //         }
    //         FileEntry::File(file_hashes)
    //     } else if full_path.is_dir() {
    //         FileEntry::Directory
    //     } else {
    //         panic!("Neither readable file nor directory");
    //     };

    //     new_ancestries.push(Ancestries {
    //         ancestries_id: AncestriesId::new(creation_time),
    //         parent_file_id: working_ancestry.parent_file_id,
    //         file_id: working_ancestry.file_id.clone(),
    //         root_file_id: workspace.root_file_id,
    //         path: working_ancestry.path.clone(),            
    //     });

    //     new_files.push(CommittedFile { 
    //         file_id: working_ancestry.file_id.clone(), 
    //         entry,
    //     });    
    // }

    // let client = reqwest::Client::builder()
    //     .cookie_provider(cookie_store())
    //     .build()?;

    // let mut form = reqwest::multipart::Form::new()
    //     .part("message", Part::text(message))
    //     .part("branch_id", Part::bytes(workspace.working_branch_id.0.as_bytes().to_vec()));

    // form = if let Some(working_commit_id) = workspace.working_commit_id {
    //     form.part("base_commit_id", Part::bytes(working_commit_id.0.as_bytes().to_vec()))
    // } else {
    //     form
    // };
    // form = form.part("root_file_id", Part::bytes(workspace.root_file_id.0.as_bytes().to_vec()));

    // for new_blob in new_blobs {
    //     form = form.part("new_blobs",  Part::bytes(new_blob.bytes.to_vec()));
    // };

    // for new_ancestry in new_ancestries {
    //     let bytes = new_ancestry.native_db_bincode_encode_to_vec()?;
    //     form = form.part("new_ancestries", Part::bytes(bytes));
    // };

    // for file in new_files {
    //     let bytes = file.native_db_bincode_encode_to_vec()?;
    //     form = form.part("new_ancestries", Part::bytes(bytes));
    // };

    // let res = client.post(workspace.repository_url.join("commit/").unwrap())
    //     .multipart(form)
    //     .send()
    //     .await?
    //     .error_for_status();

    // match res {
    //     Ok(_) => Ok(()),    
    //     Err(err) => Err(PVCSError::ReqwestError(err)),
    // }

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
