use std::collections::HashSet;

use bytes::{Bytes, BytesMut};
use chrono::Utc;
use fastcdc::v2020::StreamCDC;
use native_db::Database;

use crate::{db::vc::{blob::{Blob, BlobId}, blobsize::BlobSize, branch::Branch, commit::{Commit, CommitId}, committedwinfile::{CommittedWinFile, CommittedWinFileKey}, relationships::{branchcommits::{BranchCommits, BranchCommitsId}, commitwinfiles::{CommitWinFiles, CommitWinFilesId, CommitWinFilesKey}}, repository::{Repository, RepositoryId}, winfile::WinFileEntry, workingwinfile::{WorkingType, WorkingWinFile}, workspace::Workspace}, vcerror::VCError};

pub fn commit(db: &Database) -> Result<(), VCError> {
    let r = db.r_transaction()?;

    let blob_size = r.get().primary::<Repository>(RepositoryId::default().as_key())?.unwrap().blob_size;

    let Some(workspace) = r.get().primary::<Workspace>(0u128)? else {
        return Err(VCError::CommitError("Active workspace does not exist".to_owned()));
    };

    let Some(working_branch_id) = workspace.working_branch_id else {
        return Err(VCError::CommitError("Active branch does not exist".to_owned()));
    };      

    let Some(_branch) = r.get().primary::<Branch>(working_branch_id.as_key())? else {
        return Err(VCError::CommitError("Active branch does not exist".to_owned()));
    };    

    // Add all previously commited win files
    let mut committed = HashSet::new();
    if let Some(working_commit_id) = workspace.working_commit_id {
        committed.extend(r.scan().secondary::<CommitWinFiles>(CommitWinFilesKey::get_secondary_key_commit_id)?
            .start_with(working_commit_id.as_key())
            .map(|w| w.win_file_id)
        );
    }

    let mut new_files = Vec::with_capacity(r.len().primary::<WorkingWinFile>()? as usize);
    let mut new_blobs = Vec::<Blob>::new();
    
    for working in r.scan().primary::<WorkingWinFile>()?.all() {
        if let WorkingType::Delete = &working.entry.0 {
            committed.remove(&working.win_file_id);
        } else {
            new_files.push(CommittedWinFile { 
                win_file_id: working.win_file_id, 
                name: working.name.clone(), 
                hierarchy: working.hierarchy.clone(), 
                stat: working.stat.clone(), 
                entry: match &working.entry.1 {
                    WinFileEntry::File(bytes) => {
                        let mut file_hashes = Vec::new();
                        for blob in to_blobs(bytes, &blob_size) {
                            file_hashes.push(blob.blob_id);
                            
                            if r.get().primary::<Blob>(blob.get_primary_key())?.is_none() {
                                new_blobs.push(blob);
                            }                
                        }
                        WinFileEntry::File(file_hashes)
                    },
                    WinFileEntry::Directory => WinFileEntry::Directory,
                } 
            });
        }        
    }

    let creation_time = Utc::now();
    let commit_id = CommitId::new(creation_time);
    
    let rw = db.rw_transaction()?;{
        rw.insert(BranchCommits {
            branch_commits_id: BranchCommitsId::new(creation_time),
            branch_id: working_branch_id,
            commit_id: commit_id,
        })?;
        rw.insert(Commit {
            commit_id: commit_id,
            //ops: get_commit_ops(&to_be_commited_files),
            creation_time,
        })?;
        for file in new_files {
            rw.insert(file)?;
        }
        for win_file_id in committed {
            rw.insert(CommitWinFiles {
                commit_win_file_id: CommitWinFilesId::new(creation_time),
                commit_id,
                win_file_id,
            })?;
        }
        for blob in new_blobs {
            rw.insert(blob)?;
        }

        
        for working in r.scan().primary::<WorkingWinFile>()?.all() {
            rw.remove(working)?;
        }
    }   
    rw.commit()?;

    Ok(())
}

fn to_blobs(bytes: &BytesMut, blob_size: &BlobSize) -> Vec<Blob> {
    let mut blobs = vec![];

    for result in StreamCDC::new(&bytes[..], blob_size.min, blob_size.average, blob_size.max) {
        let chunk = &result.unwrap().data[..];
        blobs.push(Blob {
            blob_id: BlobId::new(chunk),
            bytes: Bytes::copy_from_slice(chunk),
        });
    }

    blobs
}

// fn get_commit_ops(to_be_commited_files: &Vec<CommittedWinFile>) -> Vec<CommitOp> {
//     let mut ops = Vec::new();

//     for file in to_be_commited_files {
//         ops.push(CommitOp::AddFile { file_id: file.win_file_id })
//     }  

//     ops
// }