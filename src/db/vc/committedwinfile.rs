use native_db::*;
use native_model::{native_model, Model};
use serde::{Serialize, Deserialize};
use winapi::shared::ntstatus::STATUS_INVALID_DEVICE_STATE;

use crate::vcerror::VCError;

use super::{blob::{Blob, BlobId}, winfile::{WinFile, WinFileEntry, WinFileId}, winfilestat::WinFileStat};

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
#[native_model(id = 3, version = 1)]
#[native_db(
    primary_key(get_primary_key),
    secondary_key(get_secondary_key_name),
    secondary_key(get_secondary_key_hierarchy),
    secondary_key(get_secondary_key_full, unique),
)]
pub struct CommittedWinFile {
    pub win_file_id: WinFileId,
    pub name: String,
    pub hierarchy: String,

    pub stat: WinFileStat,
    pub entry: WinFileEntry<Vec<BlobId>>,
}

impl CommittedWinFile {
    pub fn get_primary_key(&self) -> u128 {
        self.win_file_id.as_key()
    }

    pub fn get_secondary_key_name(&self) -> &String {
        &self.name
    }

    pub fn get_secondary_key_hierarchy(&self) -> &String {
        &self.hierarchy
    }

    pub fn get_secondary_key_full(&self) -> String {
        format!("{}{}", self.hierarchy, self.name)
    }
}

impl WinFile for CommittedWinFile {
    fn name(&self) -> &str {
        &self.name
    }

    fn hierarchy(&self) -> &str {
        &self.hierarchy
    }
    
    fn win_file_id(&self) -> &WinFileId {
        &self.win_file_id
    }
    
    fn stat(&self) -> &WinFileStat {
        &self.stat
    }
    
    fn size(&self, r: &transaction::RTransaction) -> Result<usize, VCError> {
        match &self.entry { // FIXME: directory sizes
            WinFileEntry::File(blob_ids) => {
                let mut size = 0usize;
                for blob_id in blob_ids {
                    let Some(blob) = r.get().primary::<Blob>(blob_id.as_key())? else {
                        return Err(VCError::VFSError(STATUS_INVALID_DEVICE_STATE));
                    };
                    size = size + blob.bytes.len();
                }
                Ok(size)
            },
            WinFileEntry::Directory => Ok(0usize),
        }
    }
}
