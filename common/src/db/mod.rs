pub mod blob;
pub mod blobsize;
pub mod branch;
pub mod commit;
pub mod committedfile;
pub mod createdefaults;
pub mod file;
pub mod lock;
pub mod metadata;
pub mod repository;
pub mod user;
pub mod watchers;
pub mod wrapper;

pub mod manytomany;
pub mod onetomany;
pub mod op;

use std::path::PathBuf;

use branch::Branch;
use commit::CommitId;
use lock::Lock;
use metadata::Metadata;
use once_cell::sync::Lazy;
use bytes::{BufMut, BytesMut};
use committedfile::CommittedFile;
use file::FileId;
use native_db::{transaction::RTransaction, Models};
use onetomany::{branchparents::BranchParents, branchcommits::BranchCommits, repositorybranches::RepositoryBranches, repositorylocks::RepositoryLocks};
use repository::Repository;

use user::User;

use crate::pvcserror::PVCSError;

use self::{blob::{Blob, BlobId}, commit::Commit, manytomany::ancestries::{Ancestries, AncestriesKey}};

pub static MODELS: Lazy<Models> = Lazy::new(|| {
    let mut models = Models::new();
    
    //Metadata
    models.define::<Metadata>().unwrap();

    //Many to Many
    models.define::<Ancestries>().unwrap();

    //One to Many
    models.define::<BranchParents>().unwrap();
    models.define::<BranchCommits>().unwrap();
    models.define::<RepositoryBranches>().unwrap();
    models.define::<RepositoryLocks>().unwrap();
    
    //Basic
    models.define::<Branch>().unwrap();
    models.define::<Commit>().unwrap();
    models.define::<CommittedFile>().unwrap();
    models.define::<Lock>().unwrap();
    models.define::<Repository>().unwrap();
    models.define::<User>().unwrap();

    models
});

pub fn get_committed(r: &RTransaction, win_file_id: &FileId) -> Result<Option<(CommittedFile, Ancestries)>, PVCSError> {
    let Some(committed) = r.get().primary::<CommittedFile>(*win_file_id)? else {
        return Ok(None);
    };

    let Some(ancestry) = r.get().secondary::<Ancestries>(AncestriesKey::parent_file_id, committed.file_id)? else {
        return Ok(None);
    };

    Ok(Some((committed, ancestry)))
} 

pub fn get_committed_from_file_name(r: &RTransaction, file_name: &str, working_commit_id: &CommitId) -> Result<Option<(CommittedFile, Ancestries)>, PVCSError> {
    let Some(working_commit) = r.get().primary::<Commit>(working_commit_id)? else {
        return Ok(None)
    };

    let ancestries_key = Ancestries::get_root_full_key(&working_commit.root_file_id, &file_name[..]);
    let Some(ancestry) = r.get().secondary::<Ancestries>(AncestriesKey::root_full_id, ancestries_key)? else {
        return Ok(None);
    };

    let Some(committed) = r.get().primary::<CommittedFile>(ancestry.file_id)? else {
        return Ok(None)
    };

    Ok(Some((committed, ancestry)))
}

pub fn split_path(file_name: &str) -> Option<(&str, &str)> {
    let index = match file_name.rfind('\\') {
        Some(index) => index,
        None => return None,
    };

    Some(file_name.split_at(index + 1))
}

pub fn file_name(full_path: &str) -> &str {
    let index = match full_path.rfind('\\') {
        Some(index) => index,
        None => return "",
    };

    full_path.split_at(index + 1).1
}

pub fn to_bytes(blob_ids: &Vec<BlobId>, blob_path: &PathBuf) -> Result<BytesMut, PVCSError> {
    let mut bytes = BytesMut::new();
    for blob_id in blob_ids {
        let Some(blob) = Blob::read(blob_path, blob_id) else {
            return Err(PVCSError::BlobError);
        };
        bytes.put(blob.bytes)
    }
    Ok(bytes)
}
