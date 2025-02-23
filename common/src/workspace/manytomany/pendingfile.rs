use native_db::{transaction::RTransaction, *};
use native_model::{native_model, Model};
use serde::{Deserialize, Serialize};
use uuid::{NoContext, Timestamp, Uuid};

use crate::{db::datetime::DateTime, pvcserror::PVCSError};

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone, Copy)]
pub struct PendingFileId(pub Uuid);

impl PendingFileId {
    pub fn new(time: &DateTime) -> Self {
        let timestamp = Timestamp::from_unix(NoContext, time.0.timestamp() as u64, time.0.timestamp_subsec_nanos());
        PendingFileId(Uuid::new_v7(timestamp))
    }
}

impl ToKey for PendingFileId {
    fn to_key(&self) -> native_db::Key {
        Key::new(self.0.as_bytes().to_vec())
    }

    fn key_names() -> Vec<String> {
        vec!["PendingFileId".to_string()]
    }
}

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
#[native_model(id = 27, version = 1)]
#[native_db]
pub struct PendingFile {
    #[primary_key]
    pub pending_file_id: PendingFileId,
    #[secondary_key(unique)]
    pub path: String,
    #[secondary_key]
    pub pending_file_type: PendindFileType,
    pub selected: bool,
}

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
pub enum PendindFileType {
    Add,
    Delete,
    Changed,
}

impl ToKey for PendindFileType {
    fn to_key(&self) -> native_db::Key {
        Key::new(bincode::serialize(self).unwrap())
    }

    fn key_names() -> Vec<String> {
        vec!["PendindFileType".to_string()]
    }
}

impl PendingFile {
    pub fn get_all(r: &RTransaction) -> Result<Vec<PendingFile>, PVCSError> {
        Ok(r.scan().primary::<PendingFile>()?
            .all()?
            .filter_map(|x| x.ok())
            .collect::<Vec<_>>())
    }
}