use bytes::BytesMut;
use native_db::*;
use native_model::{native_model, Model};
use serde::{Serialize, Deserialize};

use crate::vcerror::VCError;

use super::{winfile::{WinFile, WinFileEntry, WinFileId}, winfilestat::WinFileStat};

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
pub struct WorkingWinFileEntry(pub WinFileEntry<BytesMut>);

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
#[native_model(id = 5, version = 1)]
#[native_db(
    primary_key(get_primary_key),
    secondary_key(get_secondary_key_full, unique),
)]
pub struct WorkingWinFile {
    pub win_file_id: WinFileId,
    pub full: String,

    pub stat: WinFileStat,
    pub entry: WorkingWinFileEntry,
}

impl WorkingWinFile {
    pub fn get_primary_key(&self) -> u128 {
        self.win_file_id.as_key()
    }

    pub fn get_secondary_key_full(&self) -> String {
        self.full
    }
}

impl WinFile for WorkingWinFile {    
    fn win_file_id(&self) -> &WinFileId {
        &self.win_file_id
    }
    
    fn stat(&self) -> &WinFileStat {
        &self.stat
    }
    
    fn size(&self, _: &transaction::RTransaction) -> Result<usize, VCError> {
        match (&self.entry.0, &self.entry.1) { // FIXME: directory sizes
            WinFileEntry::File(bytes) => Ok(bytes.len()),
            WinFileEntry::Directory => Ok(0usize),
        }
    }
}
