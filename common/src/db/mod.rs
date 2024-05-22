pub mod blob;
pub mod blobsize;
pub mod branch;
pub mod commit;
pub mod committedwinfile;
pub mod repository;
pub mod winfile;
pub mod winfilestat;
pub mod workingwinfile;
pub mod workspace;

pub mod manytomany;
pub mod onetomany;
pub mod op;

use bytes::{BufMut, BytesMut};
use chrono::{DateTime, Utc};
use native_db::{transaction::{RTransaction, RwTransaction}, Database};
use winapi::um::winnt::FILE_ATTRIBUTE_DIRECTORY;

use crate::vcerror::VCError;
use crate::dbfs::windows::securitydescriptor::SecurityDescriptor;

use self::{blob::{Blob, BlobId}, commit::Commit, committedwinfile::CommittedWinFile, manytomany::{ancestries::{Ancestries, AncestriesKey}, workingancestries::{WorkingAncestries, WorkingAncestriesId, WorkingAncestriesKey}}, winfile::{WinFileEntry, WinFileId}, winfilestat::WinFileStat, workingwinfile::{WorkingWinFile, WorkingWinFileEntry}, workspace::{Workspace, WorkspaceId}};

pub fn reset_workspace(rw: &RwTransaction, now: DateTime<Utc>) -> Result<WinFileId, VCError> {
    let working_win_files = rw.scan().primary::<WorkingWinFile>()?.all().collect::<Vec<_>>();
    let working_ancestries = rw.scan().primary::<WorkingAncestries>()?.all().collect::<Vec<_>>();

    for working_win_file in working_win_files {
        rw.remove(working_win_file)?;
    }

    for working_ancestry in working_ancestries {
        rw.remove(working_ancestry)?;
    }

    let root_win_file_id = WinFileId::new(now);

    let root = WorkingWinFile {
        win_file_id: root_win_file_id,
        stat: WinFileStat {
            attributes: FILE_ATTRIBUTE_DIRECTORY,
            creation_time: now,
            last_access_time: now,
            last_write_time: now,
            security_descriptor: SecurityDescriptor::default()?.to_str()
        },
        entry: WorkingWinFileEntry(WinFileEntry::Directory),
    };

    let root_ancestry = WorkingAncestries {
        working_ancestries_id: WorkingAncestriesId::new(now),
        parent_win_file_id: None,
        full_path: "\\".to_owned(),
        win_file_id: root_win_file_id,            
    };

    let recycle_bin = WorkingWinFile {
        win_file_id: WinFileId::new(now),
        stat: WinFileStat {
            attributes: FILE_ATTRIBUTE_DIRECTORY,
            creation_time: now,
            last_access_time: now,
            last_write_time: now,
            security_descriptor: SecurityDescriptor::default()?.to_str()
        },
        entry: WorkingWinFileEntry(WinFileEntry::Directory),
    };

    let recycle_bin_ancestry = WorkingAncestries {
        working_ancestries_id: WorkingAncestriesId::new(now),
        parent_win_file_id: Some(root_win_file_id.clone()),
        full_path: "\\$RECYCLE.BIN".to_owned(),
        win_file_id: WinFileId::new(now),
    };

    rw.insert(root)?;
    rw.insert(root_ancestry)?;
    rw.insert(recycle_bin)?;
    rw.insert(recycle_bin_ancestry)?;

    Ok(root_win_file_id)
}

pub fn get_working(r: &RTransaction, win_file_id: &WinFileId) -> Result<Option<(WorkingWinFile, WorkingAncestries)>, VCError> {
    let Some(working) = r.get().primary::<WorkingWinFile>(win_file_id.0)? else {
        return Ok(None)
    };
    let Some(working_ancestry) = r.get().secondary::<WorkingAncestries>(WorkingAncestriesKey::get_secondary_key_win_file_id, win_file_id.0)? else {
        return Ok(None)
    };

    Ok(Some((working, working_ancestry)))
}

pub fn get_working_from_file_name(r: &RTransaction, file_name: &str) -> Result<Option<(WorkingWinFile, WorkingAncestries)>, VCError> {
    let Some(working_ancestry) = r.get().secondary::<WorkingAncestries>(WorkingAncestriesKey::get_secondary_key_full_path, &file_name[..])? else {
        return Ok(None);
    };
    let Some(working) = r.get().primary::<WorkingWinFile>(working_ancestry.win_file_id.0)? else {
        return Ok(None);
    };    

    Ok(Some((working, working_ancestry)))
}

pub fn get_working_from_file_name_rw(rw: &RwTransaction, file_name: &str) -> Result<Option<(WorkingWinFile, WorkingAncestries)>, VCError> {
    let Some(working_ancestry) = rw.get().secondary::<WorkingAncestries>(WorkingAncestriesKey::get_secondary_key_full_path, &file_name[..])? else {
        return Ok(None)
    };
    let Some(working) = rw.get().primary::<WorkingWinFile>(working_ancestry.win_file_id.0)? else {
        return Ok(None)
    };    

    Ok(Some((working, working_ancestry)))
}

pub fn get_committed(r: &RTransaction, win_file_id: &WinFileId) -> Result<Option<(CommittedWinFile, Ancestries)>, VCError> {
    let Some(committed) = r.get().primary::<CommittedWinFile>(win_file_id.0)? else {
        return Ok(None);
    };

    let Some(ancestry) = r.get().secondary::<Ancestries>(AncestriesKey::get_secondary_key_win_file_id, committed.win_file_id.0)? else {
        return Ok(None);
    };

    Ok(Some((committed, ancestry)))
} 

pub fn get_committed_from_file_name(r: &RTransaction, file_name: &str) -> Result<Option<(CommittedWinFile, Ancestries)>, VCError> {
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

    let Some(committed) = r.get().primary::<CommittedWinFile>(ancestry.win_file_id.0)? else {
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

pub fn is_root(db: &Database, win_file_id: &WinFileId) -> Result<bool, VCError> {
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

pub fn to_working(r: &RTransaction, committed: &CommittedWinFile, time: DateTime<Utc>) -> Result<WorkingWinFile, VCError> {
    Ok(WorkingWinFile {
        win_file_id: WinFileId::new(time),
        stat: committed.stat.clone(),
        entry: match &committed.entry {
            WinFileEntry::File(blob_ids) => WorkingWinFileEntry(WinFileEntry::File(to_bytes(r, &blob_ids)?)),
            WinFileEntry::Directory => WorkingWinFileEntry(WinFileEntry::Directory),
        },
    })
}

pub fn create_working_ancestry(rw: &RwTransaction, file_name: &str, attributes: u32, security_descriptor: &str, now: DateTime<Utc>) -> Result<Option<WinFileId>, VCError> {
    // check if parent working file already exists
    if get_working_from_file_name_rw(rw, file_name)?.is_some() {
        return Ok(None);
    };

    let Some((parent, _)) = split_path(file_name) else {
        return Ok(None);
    };
    
    let Some(parent_win_file_id) = create_working_ancestry(rw, parent, attributes, security_descriptor, now)? else {
        return Ok(None);
    };

    let win_file_id = WinFileId::new(now);
    rw.insert(WorkingWinFile {
        win_file_id,
        stat: WinFileStat {
            attributes,
            creation_time: now,
            last_access_time: now,
            last_write_time: now,
            security_descriptor: security_descriptor.to_owned(),
        },
        entry: WorkingWinFileEntry(WinFileEntry::Directory)
    })?;
    rw.insert(WorkingAncestries {
        working_ancestries_id: WorkingAncestriesId::new(now),
        parent_win_file_id: Some(parent_win_file_id),
        win_file_id,
        full_path: file_name.to_owned(),
    })?;
    
    Ok(Some(win_file_id))
}

pub fn get_children(r: &RTransaction, file_name: &str, working_ancestry: &WorkingAncestries) -> Result<Vec<WorkingAncestries>, VCError> {
    Ok(r.scan().secondary::<WorkingAncestries>(WorkingAncestries::ext_get_secondary_key_parent_win_file_id())?
            .start_with(working_ancestry.get_parent_win_file_id().0)
            .filter(|c| c.full_path != &file_name[..])
            .collect::<Vec<_>>()
    )
}

pub fn has_children(r: &RTransaction, win_file_id: &WinFileId) -> Result<bool, VCError> {
    let has_children = r.scan().secondary::<WorkingAncestries>(WorkingAncestriesKey::get_secondary_key_parent_win_file_id)?
        .start_with(win_file_id.0)
        .peekable()
        .peek()
        .is_some();

    Ok(has_children)
}