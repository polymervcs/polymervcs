use bytes::{Bytes, BytesMut};
use chrono::Utc;
use fastcdc::v2020::StreamCDC;
use native_db::Database;

use crate::{db::vc::{blob::{Blob, BlobId}, blobsize::BlobSize, branch::Branch, commit::{Commit, CommitId}, committedwinfile::CommittedWinFile, relationships::{branchcommits::{BranchCommits, BranchCommitsId}, commitwinfiles::{CommitWinFiles, CommitWinFilesId}}, repository::{Repository, RepositoryId}, winfile::WinFileEntry, workingwinfile::WorkingWinFile, workspace::Workspace}, vc::commitops::CommitOp, vcerror::VCError};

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
        to_be_cleaned_up_working_files.push(working.clone());
        to_be_commited_files.push(CommittedWinFile { 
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
                            to_be_commited_blobs.push(blob);
                        }                
                    }
                    WinFileEntry::File(file_hashes)
                },
                WinFileEntry::Directory => WinFileEntry::Directory,
            } 
        });
    }

    let mut previously_committed = r.scan().primary::<CommittedWinFile>()?.all().map(|c| c.win_file_id).collect::<Vec<_>>();
    for committed in &to_be_commited_files {
        previously_committed.push(committed.win_file_id);
    }

    let creation_time = Utc::now();
    let commit_id = CommitId::new(creation_time);
    
    let rw = db.rw_transaction()?;{
        rw.insert(BranchCommits {
            branch_commits_id: BranchCommitsId::new(creation_time),
            branch_id: active_branch_id,
            commit_id: commit_id,
        })?;
        rw.insert(Commit {
            commit_id: commit_id,
            //ops: get_commit_ops(&to_be_commited_files),
            creation_time,
        })?;
        for file in to_be_commited_files {
            rw.insert(file)?;
        }
        for win_file_id in previously_committed {
            rw.insert(CommitWinFiles {
                commit_win_file_id: CommitWinFilesId::new(creation_time),
                commit_id,
                win_file_id,
            })?;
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