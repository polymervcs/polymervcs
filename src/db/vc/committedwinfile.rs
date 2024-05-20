use native_db::*;
use native_model::{native_model, Model};
use serde::{Serialize, Deserialize};
use uuid::Uuid;
use winapi::shared::ntstatus::STATUS_INVALID_DEVICE_STATE;

use crate::vcerror::VCError;

use super::{blob::{Blob, BlobId}, winfile::{WinFile, WinFileEntry, WinFileId}, winfilestat::WinFileStat};

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
#[native_model(id = 3, version = 1)]
#[native_db(
    primary_key(get_primary_key),
)]
pub struct CommittedWinFile {
    pub win_file_id: WinFileId,
    pub stat: WinFileStat,
    pub entry: WinFileEntry<Vec<BlobId>>,
}

impl CommittedWinFile {
    pub fn get_primary_key(&self) -> Uuid {
        self.win_file_id.0
    }
}

impl WinFile for CommittedWinFile {    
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
