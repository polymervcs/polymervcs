use bytes::{Bytes, BytesMut};
use chrono::Utc;
use fastcdc::v2020::StreamCDC;
use native_db::Database;

use crate::{db::{vc::{blob::{Blob, BlobId}, blobsize::BlobSize, branch::Branch, commit::{Commit, CommitId}, committedwinfile::CommitedWinFile, workingwinfile::WorkingWinFile, workspace::{Workspace, WorkspaceId}}, windows::winfile::{WinFile, WinFileDirectory, WinFileEntry}}, vc::commitops::CommitOp, vcerror::VCError};

pub fn commit(db: &Database, blob_size: BlobSize) -> Result<(), VCError> {
    let r = db.r_transaction()?;

    let Some(workspace) = r.get().primary::<Workspace>(0u128)? else {
        return Err(VCError::CommitError("Active workspace does not exist".to_owned()));
    };

    let Some(active_branch_id) = workspace.active_branch_id else {
        return Err(VCError::CommitError("Active branch does not exist".to_owned()));
    };      

    let Some(_branch) = r.get().primary::<Branch>(active_branch_id.as_key())? else {
        return Err(VCError::CommitError("Active branch does not exist".to_owned()));
    };

    let mut to_be_commited_files = Vec::with_capacity(r.len().primary::<WorkingWinFile>()? as usize);
    let mut to_be_removed_working_files = Vec::with_capacity(r.len().primary::<WorkingWinFile>()? as usize);
    let mut to_be_commited_blobs = Vec::<Blob>::new();
    
    for working_win_file in r.scan().primary::<WorkingWinFile>()?.all() {          
        to_be_removed_working_files.push(working_win_file.clone());
        to_be_commited_files.push(CommitedWinFile( WinFile { 
            win_file_id: working_win_file.0.win_file_id, 
            name: working_win_file.0.name, 
            hierarchy: working_win_file.0.hierarchy, 
            stat: working_win_file.0.stat, 
            entry: match &working_win_file.0.entry {
                WinFileEntry::File(bytes) => {
                    let mut file_hashes = Vec::new();
                    for blob in to_blobs(bytes, &blob_size) {
                        file_hashes.push(blob.blob_id);
                        
                        if r.get().primary::<Blob>(blob.get_primary_key())?.is_none() {
                            to_be_commited_blobs.push(blob);
                        }                
                    }
                    WinFileEntry::File(file_hashes)
                },
                WinFileEntry::Directory(_) => WinFileEntry::Directory(WinFileDirectory {}),
            } 
        }));        
    }

    let creation_time = Utc::now();

    let rw = db.rw_transaction()?;{
        rw.insert(Commit {
            commit_id: CommitId::new(creation_time),
            branch_id: active_branch_id,
            ops: get_commit_ops(&to_be_commited_files, &to_be_commited_blobs),
            creation_time,
        })?;
        for file in to_be_commited_files {
            rw.insert(file)?;
        }
        for blob in to_be_commited_blobs {
            rw.insert(blob)?;
        }
        for working in to_be_removed_working_files {
            rw.remove(working)?;
        }
    }   
    rw.commit()?;

    Ok(())
}

fn to_blobs(bytes: &BytesMut, blob_size: &BlobSize) -> Vec<Blob> {
    let mut blobs = vec![];

    for result in StreamCDC::new(&bytes[..], blob_size.min, blob_size.average, blob_size.max) {
        let chunk = result.unwrap();

        blobs.push(Blob {
            blob_id: BlobId::new(&chunk.data[..]),
            bytes: Bytes::copy_from_slice(&chunk.data[..]),
        });
    }

    blobs
}

fn get_commit_ops(to_be_commited_files: &Vec<CommitedWinFile>, to_be_commited_blobs: &Vec<Blob>) -> Vec<CommitOp> {
    let mut ops = Vec::new();

    for file in to_be_commited_files {
        ops.push(CommitOp::AddFile { file_id: file.0.win_file_id })
    }

    for blob in to_be_commited_blobs {
        ops.push(CommitOp::AddBlob { blob_id: blob.blob_id });
    }    

    ops
}