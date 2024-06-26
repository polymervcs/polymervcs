pub mod blob;
pub mod blobsize;
pub mod branch;
pub mod commit;
pub mod committedfile;
pub mod file;
pub mod lock;
pub mod repository;
pub mod session;
pub mod user;
pub mod workspace;

pub mod manytomany;
pub mod onetomany;
pub mod op;

use branch::Branch;
use lock::Lock;
use manytomany::workingancestries::WorkingAncestries;
use once_cell::sync::Lazy;
use bytes::{BufMut, BytesMut};
use committedfile::CommittedFile;
use file::FileId;
use native_db::{transaction::RTransaction, Models};
use onetomany::{branchbranches::BranchBranches, branchcommits::BranchCommits, repositorybranches::RepositoryBranches, repositorylocks::RepositoryLocks, usersessions::UserSessions};
use repository::Repository;
use session::Session;
use workspace::{Workspace, WorkspaceId};

use crate::vcerror::VCError;

use self::{blob::{Blob, BlobId}, commit::Commit, manytomany::ancestries::{Ancestries, AncestriesKey}};

pub static MODELS: Lazy<Models> = Lazy::new(|| {
    let mut models = Models::new();
    models.define::<Ancestries>().unwrap();
    models.define::<WorkingAncestries>().unwrap();

    models.define::<BranchBranches>().unwrap();
    models.define::<BranchCommits>().unwrap();
    models.define::<RepositoryBranches>().unwrap();
    models.define::<RepositoryLocks>().unwrap();
    models.define::<UserSessions>().unwrap();

    models.define::<Blob>().unwrap();
    models.define::<Branch>().unwrap();
    models.define::<Commit>().unwrap();
    models.define::<CommittedFile>().unwrap();
    models.define::<Lock>().unwrap();
    models.define::<Repository>().unwrap();
    models.define::<Workspace>().unwrap();
    models.define::<Session>().unwrap();

    models
});

pub fn get_committed(r: &RTransaction, win_file_id: &FileId) -> Result<Option<(CommittedFile, Ancestries)>, VCError> {
    let Some(committed) = r.get().primary::<CommittedFile>(*win_file_id)? else {
        return Ok(None);
    };

    let Some(ancestry) = r.get().secondary::<Ancestries>(AncestriesKey::parent_file_id, committed.file_id)? else {
        return Ok(None);
    };

    Ok(Some((committed, ancestry)))
} 

pub fn get_committed_from_file_name(r: &RTransaction, file_name: &str) -> Result<Option<(CommittedFile, Ancestries)>, VCError> {
    let workspace = r.get().primary::<Workspace>(WorkspaceId::default())?.unwrap();
    let Some(working_commit_id) = workspace.working_commit_id else {
        return Ok(None)
    };

    let Some(working_commit) = r.get().primary::<Commit>(working_commit_id)? else {
        return Ok(None)
    };

    let ancestries_key = Ancestries::get_root_full_key(&working_commit.root_win_file_id, &file_name[..]);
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

pub fn to_bytes(r: &RTransaction, blob_ids: &Vec<BlobId>) -> Result<BytesMut, VCError> {
    let mut bytes = BytesMut::new();
    for blob_id in blob_ids {
        let blob = r.get().primary::<Blob>(*blob_id)?.unwrap();
        bytes.put(blob.bytes)
    }
    Ok(bytes)
}
