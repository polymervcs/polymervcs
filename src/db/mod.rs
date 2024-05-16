use bytes::{BufMut, BytesMut};
use chrono::{DateTime, Utc};
use native_db::{db_type::{DatabaseSecondaryKeyOptions, KeyDefinition}, transaction::RTransaction, Input};

use crate::vcerror::VCError;

use self::vc::{blob::{Blob, BlobId}, committedwinfile::CommittedWinFile, winfile::{WinFile, WinFileEntry}, workingwinfile::{WorkingType, WorkingWinFile, WorkingWinFileEntry}};

pub mod windows;
pub mod vc;

pub fn split_path<'a>(file_name: &'a String) -> Option<(&str, &str)> {
    
    let index = match file_name.rfind('\\') {
        Some(index) => index,
        None => return None,
    };

    Some(file_name.split_at(index + 1))
}

pub fn children<T: Input + WinFile, K: KeyDefinition<DatabaseSecondaryKeyOptions>>(r: &RTransaction, win_file: &T, key_def: K, file_name: &str) -> Result<Vec<T>, VCError> {
    let vec = r.scan().secondary::<T>(key_def)?
        .start_with(win_file.hierarchy())
        .filter(|w| w.hierarchy() == file_name)
        .collect::<Vec<_>>();
    Ok(vec)  
}

pub fn has_children<T: Input + WinFile, K: KeyDefinition<DatabaseSecondaryKeyOptions>>(r: &RTransaction, win_file: &T, key_def: K, file_name: &str) -> Result<bool, VCError> {
    let has_children = r.scan().secondary::<T>(key_def)?
        .start_with(win_file.hierarchy())
        .filter(|w| w.hierarchy().len() != win_file.hierarchy().len())
        .peekable()
        .peek()
        .is_some();
    Ok(has_children)
}

pub fn is_root<T: Input + WinFile>(win_file: &T) -> bool {
    (win_file.name() == "\\" || win_file.name() == "") && win_file.hierarchy() == ""
}

pub fn to_bytes(r: &RTransaction, blob_ids: &Vec<BlobId>) -> Result<BytesMut, VCError> {
    let mut bytes = BytesMut::new();
    for blob_id in blob_ids {
        let blob = r.get().primary::<Blob>(blob_id.as_key())?.unwrap();
        bytes.put(blob.bytes)
    }
    Ok(bytes)
}

pub fn to_working(committed: &CommittedWinFile, working_type: WorkingType, r: &RTransaction) -> Result<WorkingWinFile, VCError> {
    Ok(WorkingWinFile {
        win_file_id: committed.win_file_id,
        name: committed.name.clone(),
        hierarchy: committed.hierarchy.clone(),
        stat: committed.stat.clone(),
        entry: match &committed.entry {
            WinFileEntry::File(blob_ids) => WorkingWinFileEntry(working_type, WinFileEntry::File(to_bytes(r, &blob_ids)?)),
            WinFileEntry::Directory => WorkingWinFileEntry(working_type, WinFileEntry::Directory),
        },
    })
}
