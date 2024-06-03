use bytes::{Bytes, BytesMut};
use chrono::Utc;
use fastcdc::v2020::StreamCDC;
use native_db::Database;

use crate::{db::{blob::{Blob, BlobId}, blobsize::BlobSize, branch::Branch, commit::{Commit, CommitId}, committedfile::CommittedFile, file::{File, FileEntry, FileId}, manytomany::{ancestries::{Ancestries, AncestriesId}, workingancestries::WorkingAncestries}, onetomany::branchcommits::{BranchCommits, BranchCommitsId}, repository::{Repository, RepositoryId}, reset_workspace, workspace::{Workspace, WorkspaceId}}, vcerror::VCError};

pub fn commit(db: &Database) -> Result<(), VCError> {
    // let r = db.r_transaction()?;

    // let blob_size = r.get().primary::<Repository>(RepositoryId::default().0)?.unwrap().blob_size;

    // let Some(workspace) = r.get().primary::<Workspace>( WorkspaceId::default().0)? else {
    //     return Err(VCError::CommitError("Active workspace does not exist".to_owned()));
    // };

    // let Some(working_branch_id) = &workspace.working_branch_id else {
    //     return Err(VCError::CommitError("Working Branch ID does not exist".to_owned()));
    // };      

    // let Some(_branch) = r.get().primary::<Branch>(&working_branch_id.0)? else {
    //     return Err(VCError::CommitError("Working Branch does not exist".to_owned()));
    // };

    // let now = Utc::now();

    // let root_file = CommittedFile {
    //     file_id: FileId::new(now),
    //     entry: FileEntry::Directory,
    // };

    // let mut new_files = vec![];
    // let mut new_ancestries = vec![];
    // let mut new_blobs = vec![];
    
    // let creation_time = Utc::now();
    // let commit_id = CommitId::new(creation_time);

    // for working_ancestry in r.scan().primary::<WorkingAncestries>()?.all() {
        

    //     let Some(working) = r.get().primary::<WorkingFile>(working_ancestry.file_id.0)? else {
    //         return Err(VCError::CommitError("Corresponding WorkingWinFile not found".to_owned()));
    //     };

    //     new_ancestries.push(Ancestries {
    //         parent_child_file_id: AncestriesId::new(creation_time),
    //         parent_file_id: working_ancestry.parent_file_id,
    //         root_file_id: root_file.file_id,
    //         full_path: working_ancestry.path,
    //         win_file_id: working_ancestry.file_id.clone(),
    //     });

    //     new_files.push(CommittedFile { 
    //         file_id: working.win_file_id, 
    //         entry: match &working.entry.0 {
    //             FileEntry::File(bytes) => {
    //                 let mut file_hashes = Vec::new();
    //                 for blob in to_blobs(bytes, &blob_size) {
    //                     file_hashes.push(blob.blob_id);
                        
    //                     if r.get().primary::<Blob>(blob.get_primary_key())?.is_none() {
    //                         new_blobs.push(blob);
    //                     }                
    //                 }
    //                 FileEntry::File(file_hashes)
    //             },
    //             FileEntry::Directory => FileEntry::Directory,
    //         },
    //     });    
    // }
    
    // let rw = db.rw_transaction()?;{
    //     rw.insert(Commit {
    //         commit_id,
    //         creation_time,
    //         root_win_file_id:  workspace.root_file_id,
    //     })?;
    //     rw.insert(BranchCommits {
    //         branch_commits_id: BranchCommitsId::new(creation_time),
    //         branch_id: working_branch_id.clone(),
    //         commit_id,
    //     })?;
    //     for file in new_files {
    //         rw.insert(file)?;
    //     }
    //     for ancestry in new_ancestries {
    //         rw.insert(ancestry)?;
    //     }
    //     for blob in new_blobs {
    //         rw.insert(blob)?;
    //     }
        
    //     let root_win_file_id = reset_workspace(&rw, creation_time)?;
    //     rw.update(workspace.clone(), Workspace {
    //         workspace_id: workspace.workspace_id.clone(),
    //         name: workspace.name.clone(),
    //         repository_id: workspace.repository_id.clone(),
    //         working_branch_id: workspace.working_branch_id,
    //         working_commit_id: Some(commit_id)
    //     })?;
    // }   
    // rw.commit()?;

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
