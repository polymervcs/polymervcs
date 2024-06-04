use std::{env, fs::File, io, path::{Path, PathBuf}};

use bytes::Bytes;
use chrono::Utc;
use fastcdc::v2020::StreamCDC;
use native_db::DatabaseBuilder;

use crate::{db::{blob::{Blob, BlobId}, blobsize::BlobSize, branch::Branch, commit::{Commit, CommitId}, committedfile::CommittedFile, file::FileEntry, manytomany::{ancestries::{Ancestries, AncestriesId}, workingancestries::WorkingAncestries}, onetomany::branchcommits::{BranchCommits, BranchCommitsId}, repository::{Repository, RepositoryId}, workspace::{Workspace, WorkspaceId}}, vcerror::VCError};

use super::{open::open, reset::reset};

pub fn commit(message: &String) -> Result<(), VCError> {
    let db_path = env::current_dir()?.join("vc.db");
    if !db_path.try_exists()? {
        return Err(VCError::CommitError("A version control repo does not seem to exist at in this directory".to_owned()));
    }

    let mut builder = DatabaseBuilder::new();
    let db = open(&db_path, &mut builder)?;
    let r = db.r_transaction()?;

    let blob_size = r.get().primary::<Repository>(RepositoryId::default().0)?.unwrap().blob_size;

    let Some(workspace) = r.get().primary::<Workspace>( WorkspaceId::default().0)? else {
        return Err(VCError::CommitError("Active workspace does not exist".to_owned()));
    };

    let Some(working_branch_id) = &workspace.working_branch_id else {
        return Err(VCError::CommitError("Working Branch ID does not exist".to_owned()));
    };      

    let Some(_branch) = r.get().primary::<Branch>(&working_branch_id.0)? else {
        return Err(VCError::CommitError("Working Branch does not exist".to_owned()));
    };

    let root_file = CommittedFile {
        file_id: workspace.root_file_id,
        entry: FileEntry::Directory,
    };

    let mut new_files = vec![];
    let mut new_ancestries = vec![];
    let mut new_blobs = vec![];
    
    let creation_time = Utc::now();
    let commit_id = CommitId::new(creation_time);

    let working_dir = env::current_dir()?;
    for working_ancestry in r.scan().primary::<WorkingAncestries>()?.all() {
        let full_path = working_dir.join(&working_ancestry.path);
        if !Path::try_exists(&full_path)? {
            continue;
        }
        
        let entry = if full_path.is_file() {
            let mut file_hashes = Vec::new();
            for blob in to_blobs(&full_path, &blob_size) {
                file_hashes.push(blob.blob_id);
                
                if r.get().primary::<Blob>(blob.get_primary_key())?.is_none() {
                    new_blobs.push(blob);
                }                
            }
            FileEntry::File(file_hashes)
        } else if full_path.is_dir() {
            FileEntry::Directory
        } else {
            return Err(VCError::IOError(io::Error::new(io::ErrorKind::PermissionDenied, "Neither readable file nor directory")));
        };

        new_ancestries.push(Ancestries {
            ancestries_id: AncestriesId::new(creation_time),
            parent_file_id: working_ancestry.parent_file_id,
            file_id: working_ancestry.file_id.clone(),
            root_file_id: root_file.file_id,
            path: working_ancestry.path.clone(),            
        });

        new_files.push(CommittedFile { 
            file_id: working_ancestry.file_id.clone(), 
            entry,
        });    
    }
    
    let rw = db.rw_transaction()?;{
        rw.insert(Commit {
            commit_id,
            creation_time,
            message: message.clone(),
            root_win_file_id: workspace.root_file_id,
        })?;
        rw.insert(BranchCommits {
            branch_commits_id: BranchCommitsId::new(creation_time),
            branch_id: working_branch_id.clone(),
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
        
        let mut workspace_new = workspace.clone();
        workspace_new.working_commit_id = Some(commit_id);
        workspace_new.root_file_id = reset(&rw, creation_time)?;

        rw.update(workspace, workspace_new)?;
    }   
    rw.commit()?;

    Ok(())
}

fn to_blobs(path: &PathBuf, blob_size: &BlobSize) -> Vec<Blob> {
    let source = File::open(path).unwrap();    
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
