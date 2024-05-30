pub mod blob;
pub mod blobsize;
pub mod branch;
pub mod commit;
pub mod committedfile;
pub mod repository;
pub mod file;
pub mod workspace;

pub mod manytomany;
pub mod onetomany;
pub mod op;

use bytes::{BufMut, BytesMut};
use chrono::{DateTime, Utc};
use committedfile::CommittedFile;
use file::FileId;
use native_db::{transaction::{RTransaction, RwTransaction}, Database};
use workspace::{Workspace, WorkspaceId};

use crate::vcerror::VCError;

use self::{blob::{Blob, BlobId}, commit::Commit, manytomany::ancestries::{Ancestries, AncestriesKey}};

pub fn reset_workspace(rw: &RwTransaction, now: DateTime<Utc>) -> Result<FileId, VCError> {
    // FIXME
    Ok(FileId::new(now))
}

pub fn get_committed(r: &RTransaction, win_file_id: &FileId) -> Result<Option<(CommittedFile, Ancestries)>, VCError> {
    let Some(committed) = r.get().primary::<CommittedFile>(win_file_id.0)? else {
        return Ok(None);
    };

    let Some(ancestry) = r.get().secondary::<Ancestries>(AncestriesKey::get_secondary_key_win_file_id, committed.win_file_id.0)? else {
        return Ok(None);
    };

    Ok(Some((committed, ancestry)))
} 

pub fn get_committed_from_file_name(r: &RTransaction, file_name: &str) -> Result<Option<(CommittedFile, Ancestries)>, VCError> {
    let workspace = r.get().primary::<Workspace>(WorkspaceId::default().0)?.unwrap();
    let Some(working_commit_id) = workspace.working_commit_id else {
        return Ok(None)
    };

    let Some(working_commit) = r.get().primary::<Commit>(working_commit_id.0)? else {
        return Ok(None)
    };

    let ancestries_key = Ancestries::get_root_full_key(&working_commit.root_win_file_id, &file_name[..]);
    let Some(ancestry) = r.get().secondary::<Ancestries>(AncestriesKey::get_secondary_key_root_full_id, ancestries_key)? else {
        return Ok(None);
    };

    let Some(committed) = r.get().primary::<CommittedFile>(ancestry.win_file_id.0)? else {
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

pub fn is_root(db: &Database, win_file_id: &FileId) -> Result<bool, VCError> {
    let r = db.r_transaction()?;

    let Some(workspace) = r.get().primary::<Workspace>(WorkspaceId::default().0)? else {
        return Err(VCError::CommitError("Active Workspace does not exist".to_owned()));
    };
    
    Ok(&workspace.root_win_file_id == win_file_id)
}

pub fn to_bytes(r: &RTransaction, blob_ids: &Vec<BlobId>) -> Result<BytesMut, VCError> {
    let mut bytes = BytesMut::new();
    for blob_id in blob_ids {
        let blob = r.get().primary::<Blob>(blob_id.as_key())?.unwrap();
        bytes.put(blob.bytes)
    }
    Ok(bytes)
}
