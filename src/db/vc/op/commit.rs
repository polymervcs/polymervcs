use bytes::{Bytes, BytesMut};
use chrono::Utc;
use fastcdc::v2020::StreamCDC;
use native_db::Database;

use crate::{db::vc::{blob::{Blob, BlobId}, blobsize::BlobSize, branch::Branch, commit::{Commit, CommitId}, committedwinfile::CommittedWinFile, manytomany::{ancestries::{Ancestries, AncestriesId}, workingancestries::WorkingAncestries}, onetomany::branchcommits::{BranchCommits, BranchCommitsId}, repository::{Repository, RepositoryId}, winfile::WinFileEntry, workingwinfile::WorkingWinFile, workspace::{Workspace, WorkspaceId}}, vcerror::VCError};

pub fn commit(db: &Database) -> Result<(), VCError> {
    let r = db.r_transaction()?;

    let blob_size = r.get().primary::<Repository>(RepositoryId::default().as_key())?.unwrap().blob_size;

    let Some(workspace) = r.get().primary::<Workspace>( WorkspaceId::default().as_key())? else {
        return Err(VCError::CommitError("Active workspace does not exist".to_owned()));
    };

    let Some(root_win_file) = r.get().primary::<WorkingWinFile>(workspace.root_win_file_id.as_key())? else {
        return Err(VCError::CommitError("Workspace root does not exist".to_owned()));
    };

    let Some(working_branch_id) = workspace.working_branch_id else {
        return Err(VCError::CommitError("Working Branch ID does not exist".to_owned()));
    };      

    let Some(_branch) = r.get().primary::<Branch>(working_branch_id.as_key())? else {
        return Err(VCError::CommitError("Working Branch does not exist".to_owned()));
    };


    let mut new_files = Vec::with_capacity(r.len().primary::<WorkingWinFile>()? as usize);
    let mut new_ancestries = Vec::with_capacity(r.len().primary::<WorkingAncestries>()? as usize);
    let mut new_blobs = Vec::<Blob>::new();
    
    let creation_time = Utc::now();
    let commit_id = CommitId::new(creation_time);

    for working in r.scan().primary::<WorkingWinFile>()?.all() {
        new_files.push(CommittedWinFile { 
            win_file_id: working.win_file_id, 
            stat: working.stat.clone(), 
            entry: match &working.entry.0 {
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
            },
        });     
    }

    for working in r.scan().primary::<WorkingAncestries>()?.all() {
        new_ancestries.push(Ancestries {
            parent_child_win_file_id: AncestriesId::new(creation_time),
            parent_win_file_id: working.parent_win_file_id,
            root_win_file_id: root_win_file.win_file_id,
            full_path: working.full_path,
            win_file_id: working.win_file_id,
        }); 
    }
    
    let rw = db.rw_transaction()?;{
        rw.insert(Commit {
            commit_id,
            creation_time,
            root_win_file_id: workspace.root_win_file_id,
        })?;
        rw.insert(BranchCommits {
            branch_commits_id: BranchCommitsId::new(creation_time),
            branch_id: working_branch_id,
            commit_id,
        })?;
        for file in new_files {
            rw.insert(file)?;
        }
        for ancestry in new_ancestries {
            rw.insert(ancestry)?;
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
