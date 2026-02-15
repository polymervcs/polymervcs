use native_db::{transaction::{RTransaction, RwTransaction}, *};
use native_model::{native_model, Model};
use serde::{Deserialize, Serialize};
use uuid::{NoContext, Timestamp, Uuid};

use crate::{db::{datetime::DateTime, diff::DiffType, file::FileId}, pvcserror::PVCSError};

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
    pub path: String,
    #[secondary_key]
    pub diff_type: DiffType,
    pub is_dir: bool,
    pub selected: bool,
}

impl PendingFile {
    pub fn get_r(r: &RTransaction, path: String) -> Result<Option<PendingFile>, PVCSError> {
        Ok(r.get().primary::<PendingFile>(path)?)
    }

    pub fn get_rw(rw: &RwTransaction, path: String) -> Result<Option<PendingFile>, PVCSError> {
        Ok(rw.get().primary::<PendingFile>(path)?)
    }

    pub fn get_descendants_r(r: &RTransaction, path: String) -> Result<Vec<PendingFile>, PVCSError> {
        Ok(r.scan().primary::<PendingFile>()?
            .start_with(path.clone())?
            .filter_map(|x| x.ok())
            .filter(|x| x.path != path ) //Remove the path itself
            .collect::<Vec<_>>())
    }

    pub fn get_descendants_rw(rw: &RwTransaction, path: String) -> Result<Vec<PendingFile>, PVCSError> {
        Ok(rw.scan().primary::<PendingFile>()?
            .start_with(path.clone())?
            .filter_map(|x| x.ok())
            .filter(|x| x.path != path ) //Remove the path itself
            .collect::<Vec<_>>())
    }

    pub fn get_all_r(r: &RTransaction) -> Result<Vec<PendingFile>, PVCSError> {
        Ok(r.scan().primary::<PendingFile>()?
            .all()?
            .filter_map(|x| x.ok())
            .collect::<Vec<_>>())
    }

    pub fn get_all_rw(rw: &RwTransaction) -> Result<Vec<PendingFile>, PVCSError> {
        Ok(rw.scan().primary::<PendingFile>()?
            .all()?
            .filter_map(|x| x.ok())
            .collect::<Vec<_>>())
    }

    pub fn has_any_rw(rw: &RwTransaction) -> Result<bool, PVCSError> {
        Ok(rw.len().primary::<PendingFile>()? > 0)
    }
}
