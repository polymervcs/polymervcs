use bytes::{BufMut, BytesMut};
use chrono::{DateTime, Utc};
use native_db::{transaction::{RTransaction, RwTransaction}, Database};
use winapi::shared::ntstatus::STATUS_ACCESS_DENIED;

use crate::vcerror::VCError;

use self::vc::{blob::{Blob, BlobId}, commit::Commit, committedwinfile::{CommittedWinFile, CommittedWinFileKey}, manytomany::{ancestries::{Ancestries, AncestriesKey}, workingancestries::{WorkingAncestries, WorkingAncestriesId, WorkingAncestriesKey}}, winfile::{WinFile, WinFileEntry, WinFileId}, winfilestat::WinFileStat, workingwinfile::{WorkingWinFile, WorkingWinFileEntry, WorkingWinFileKey}, workspace::{Workspace, WorkspaceId}};

pub mod windows;
pub mod vc;

pub fn get_working(db: &Database, win_file_id: &WinFileId) -> Result<Option<(WorkingWinFile, WorkingAncestries)>, VCError> {
    let r = db.r_transaction()?;

    let working = r.get().primary::<WorkingWinFile>(win_file_id)?;
    let working_ancestry = r.get().secondary::<WorkingAncestries>(WorkingAncestriesKey::get_secondary_key_child_win_file_id, win_file_id.as_key())?;

    if let (Some(working), Some(working_ancestry)) = (working, working_ancestry) {
        Ok(Some((working, working_ancestry)))
    } else {
        Ok(None)
    }
}

pub fn get_working_from_file_name(db: &Database, file_name: &str) -> Result<Option<(WorkingWinFile, WorkingAncestries)>, VCError> {
    let r = db.r_transaction()?;
    let Some(working) = r.get().secondary::<WorkingWinFile>(WorkingWinFileKey::get_secondary_key_full, file_name)? else {
        return Ok(None)
    };
    let Some(working_ancestry) = r.get().secondary::<WorkingAncestries>(WorkingAncestriesKey::get_secondary_key_child_win_file_id, working.win_file_id.as_key())? else {
        return Ok(None)
    };

    Ok(Some((working, working_ancestry)))
}

pub fn get_committed(db: &Database, win_file_id: &WinFileId) -> Result<(CommittedWinFile, Ancestries), VCError> {
    let r = db.r_transaction()?;
    Ok((
        r.get().primary::<CommittedWinFile>(win_file_id)?,
        r.get().secondary::<Ancestries>(AncestriesKey::get_secondary_key_child_win_file_id, win_file_id.as_key())?
    ))
} 

pub fn get_committed_from_file_name(db: &Database, file_name: &str) -> Result<Option<(CommittedWinFile, Ancestries)>, VCError> {
    let r = db.r_transaction()?;

    let workspace = r.get().primary::<Workspace>(WorkspaceId::default().as_key())?.unwrap();
    let Some(working_commit_id) = workspace.working_commit_id else {
        return Ok(None)
    };

    let Some(working_commit) = r.get().primary::<Commit>(working_commit_id)? else {
        return Ok(None)
    };
    
    let root_win_file = r.get().primary::<CommittedWinFile>(working_commit.root_win_file_id)?.unwrap() else {
        return Ok(None)
    };

    r.scan().primary::<Ancestries>(AncestriesKey::)

    let Some(committed) = r.get().secondary::<CommittedWinFile>(CommittedWinFileKey::get_secondary_key_full, file_name)? else {
        return Ok(None)
    };
    let Some(committed_ancestry) = r.get().secondary::<Ancestries>(AncestriesKey::get_secondary_key_child_win_file_id, committed.win_file_id.as_key())? else {
        return Ok(None)
    };

    Ok(Some((committed, committed_ancestry)))
}

pub fn ensure_working(db: &Database, win_file_id: &WinFileId, time: DateTime<Utc>) -> Result<(WorkingWinFile, WorkingAncestries), VCError> {
    let r = db.r_transaction()?;
    
    if let (Some(working), Some(working_ancestry)) = get_working(db, &win_file_id) {
        return Ok((working, working_ancestry));
    } else if let (Some(committed), Some(ancestry)) = get_committed(db, &win_file_id) {
        
        let working = to_working(&committed, &r, time)?;
        let working_ancestry = to_working_ancestry(&ancestry, &r, time)?;

        let rw = db.rw_transaction()?;
        rw.insert(working)?;
        rw.insert(working_ancestry)?;
        rw.commit()?;
        return Ok((working, working_ancestry));
    }
    

}

pub fn split_path(file_name: &str) -> Option<(&str, &str)> {
    let index = match file_name.rfind('\\') {
        Some(index) => index,
        None => return None,
    };

    Some(file_name.split_at(index + 1))
}

pub fn is_root(db: &Database, win_file_id: &WinFileId) -> Result<bool, VCError> {
    let r = db.r_transaction()?;

    let Some(workspace) = r.get().primary::<Workspace>(WorkspaceId::default().as_key())? else {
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

pub fn to_working(committed: &CommittedWinFile, r: &RTransaction, time: DateTime<Utc>) -> Result<WorkingWinFile, VCError> {
    Ok(WorkingWinFile {
        win_file_id: WinFileId::new(time),
        full: committed.full.clone(),
        stat: committed.stat.clone(),
        entry: match &committed.entry {
            WinFileEntry::File(blob_ids) => WorkingWinFileEntry(WinFileEntry::File(to_bytes(r, &blob_ids)?)),
            WinFileEntry::Directory => WorkingWinFileEntry(WinFileEntry::Directory),
        },
    })
}

fn update_working_ancestry(rw: &RwTransaction, file_name: &str, attributes: u32, security_descriptor: String, now: DateTime<Utc>) -> Result<WinFileId, VCError> {
    let full = file_name.clone();
    if let Some((parent, _)) = split_path(file_name) {
        
        if let Some(working) = rw.get().secondary::<WorkingWinFile>(WorkingWinFileKey::get_secondary_key_full, parent)? {
            return Ok(working.win_file_id);
        }

        let parent = update_working_ancestry(rw, parent, attributes, security_descriptor, now)?;
        rw.insert(WorkingWinFile {
            win_file_id: WinFileId::new(now),
            full: full.to_owned(),
            stat: WinFileStat {
                attributes,
                creation_time: now,
                last_access_time: now,
                last_write_time: now,
                security_descriptor,
            },
            entry: WorkingWinFileEntry(WinFileEntry::Directory)
        })?;
    }

    Err(VCError::VFSError(STATUS_ACCESS_DENIED))
}
