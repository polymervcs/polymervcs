use bytes::{Bytes, BytesMut};
use chrono::Utc;
use fastcdc::v2020::StreamCDC;
use native_db::Database;

use crate::{db::{vc::{blob::{Blob, BlobId}, blobsize::BlobSize, branch::Branch, commit::{Commit, CommitId}, committedwinfile::CommittedWinFile, iswinfile::IsWinFile, relationships::branchcommit::{BranchCommit, BranchCommitId}, repository::{Repository, RepositoryId}, workingwinfile::WorkingWinFile, workspace::{Workspace, WorkspaceId}}, windows::winfile::{WinFile, WinFileDirectory, WinFileEntry}}, vc::commitops::CommitOp, vcerror::VCError};

pub fn commit(db: &Database) -> Result<(), VCError> {
    let r = db.r_transaction()?;

    let blob_size = r.get().primary::<Repository>(RepositoryId::default().as_key())?.unwrap().blob_size;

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
    let mut to_be_cleaned_up_working_files = Vec::with_capacity(r.len().primary::<WorkingWinFile>()? as usize);
    let mut to_be_commited_blobs = Vec::<Blob>::new();
    
    for working in r.scan().primary::<WorkingWinFile>()?.all() {          
        let win_file = working.win_file();        
        to_be_cleaned_up_working_files.push(working.clone());
        to_be_commited_files.push(CommittedWinFile::new(WinFile { 
            win_file_id: win_file.win_file_id, 
            name: win_file.name.clone(), 
            hierarchy: win_file.hierarchy.clone(), 
            stat: win_file.stat.clone(), 
            entry: match &win_file.entry {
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
    let commit_id = CommitId::new(creation_time);

    let rw = db.rw_transaction()?;{
        rw.insert(BranchCommit {
            branch_commit_id: BranchCommitId::new(creation_time),
            branch_id: active_branch_id,
            commit_id: commit_id,
        })?;
        rw.insert(Commit {
            commit_id: commit_id,
            ops: get_commit_ops(&to_be_commited_files, &to_be_commited_blobs),
            creation_time,
        })?;
        for file in to_be_commited_files {
            rw.insert(file)?;
        }
        for blob in to_be_commited_blobs {
            rw.insert(blob)?;
        }

        
        for working in to_be_cleaned_up_working_files {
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

fn get_commit_ops(to_be_commited_files: &Vec<CommittedWinFile>, to_be_commited_blobs: &Vec<Blob>) -> Vec<CommitOp> {
    let mut ops = Vec::new();

    for file in to_be_commited_files {
        ops.push(CommitOp::AddFile { file_id: file.win_file().win_file_id })
    }

    for blob in to_be_commited_blobs {
        ops.push(CommitOp::AddBlob { blob_id: blob.blob_id });
    }    

    ops
}