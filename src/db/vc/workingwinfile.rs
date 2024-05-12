use bytes::BytesMut;
use chrono::{DateTime, Utc};
use native_db::*;
use native_model::{native_model, Model};
use serde::{Serialize, Deserialize};

use crate::{db::windows::{winfile::{WinFile, WinFileDirectory, WinFileEntry, WinFileId}, winfilestat::WinFileStat}, dbfs::windows::{fileattributes::FileAttributes, securitydescriptor::SecurityDescriptor}};

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
#[native_model(id = 6, version = 1)]
#[native_db(
    primary_key(get_primary_key),
    secondary_key(get_secondary_key_name),
    secondary_key(get_secondary_key_hierarchy),
    secondary_key(get_secondary_key_full, unique),
)]
pub struct WorkingWinFile(pub WinFile<BytesMut>);

impl WorkingWinFile {
    pub fn get_primary_key(&self) -> u128 {
        self.0.win_file_id.as_key()
    }

    pub fn get_secondary_key_name(&self) -> &String {
        &self.0.name
    }

    pub fn get_secondary_key_hierarchy(&self) -> &String {
        &self.0.hierarchy
    }

    pub fn get_secondary_key_full(&self) -> String {
        format!("{}{}", self.0.hierarchy, self.0.name)
    }

    pub fn new_root(time: DateTime<Utc>) -> Self {
        let security_descriptor = SecurityDescriptor::default().unwrap();

        Self(WinFile::<BytesMut>{
            win_file_id: WinFileId::new(time),
            name: "\\".to_owned(),
            hierarchy: "".to_owned(),
            stat: WinFileStat {
                creation_time: time,
                last_access_time: time,
                last_write_time: time,
                attributes: FileAttributes { value: 0u32 },
                security_descriptor: security_descriptor.to_str(),
                pending_delete: false
            },
            entry: WinFileEntry::Directory(WinFileDirectory{})
        })
    }
}
