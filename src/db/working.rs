use std::time::SystemTime;

use bytes::BytesMut;
use native_db::*;
use native_model::{native_model, Model};
use serde::{Serialize, Deserialize};
use uuid::{NoContext, Timestamp, Uuid};

use crate::dbfs::windows::securitydescriptor::SecurityDescriptor;

use super::{winfile::{WinFile, WinFileDirectory, WinFileEntry}, winfileclosuretable::WinFileClosureTable, winfilehierarchy::WinFileHierarchy, winfilestat::WinFileStat};

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
#[native_model(id = 3, version = 1)]
#[native_db(primary_key(get_primary_key), secondary_key(get_secondary_key))]
pub struct WorkingWinFile(pub WinFile<BytesMut>);

impl WorkingWinFile {
    pub fn get_primary_key(&self) -> u128 {
        self.0.win_file_id.as_u128()
    }

    pub fn get_secondary_key(&self) -> &String {
        &self.0.name
    }

    pub fn root_win_file_id() -> Uuid {
        Uuid::new_v7(Timestamp::from_unix(NoContext, 0, 0))
    }

    pub fn root() -> Self {
        Self(WinFile::<BytesMut>{
            win_file_id: WorkingWinFile::root_win_file_id(),
            name: "".to_owned(),
            stat: WinFileStat {
                creation_time: SystemTime::now(),
                last_access_time: SystemTime::now(),
                last_write_time: SystemTime::now(),
                attributes: crate::dbfs::windows::fileattributes::FileAttributes { value: 0u32 },
                security_descriptor: SecurityDescriptor::default().to_str()
            },
            entry: WinFileEntry::Directory(WinFileDirectory{})
        })
    }
}

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
#[native_model(id = 6, version = 1)]
#[native_db(
    primary_key(get_primary_key),
    secondary_key(get_secondary_key),
)]
pub struct WorkingWinFileHierarchy(pub WinFileHierarchy);

impl WorkingWinFileHierarchy {
    pub fn get_primary_key(&self) -> u128 {
        self.0.win_file_id.as_u128()
    }

    pub fn get_secondary_key(&self) -> &String {
        &self.0.hierarchy
    }
}