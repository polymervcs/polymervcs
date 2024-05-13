use bytes::BytesMut;
use chrono::{DateTime, Utc};
use native_db::{transaction::RTransaction, *};
use native_model::{native_model, Model};
use serde::{Serialize, Deserialize};

use crate::{db::windows::{winfile::{WinFile, WinFileDirectory, WinFileEntry, WinFileId}, winfilestat::WinFileStat}, dbfs::windows::{fileattributes::FileAttributes, securitydescriptor::SecurityDescriptor}};

use super::iswinfile::IsWinFile;

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
#[native_model(id = 6, version = 1)]
#[native_db(
    primary_key(get_primary_key),
    secondary_key(get_secondary_key_name),
    secondary_key(get_secondary_key_hierarchy),
    secondary_key(get_secondary_key_full, unique),
)]
pub struct WorkingWinFile {
    win_file: WinFile<BytesMut>,
}

impl IsWinFile<BytesMut> for WorkingWinFile {
    fn new(win_file: WinFile<BytesMut>) -> Self {
        Self { win_file }
    }

    fn win_file(&self) -> &WinFile<BytesMut> {
        &self.win_file
    }

    fn win_file_mut(&mut self) -> &mut WinFile<BytesMut> {
        &mut self.win_file
    }
    
    fn win_file_size(&self, _: &RTransaction) -> Result<(bool, usize), crate::vcerror::VCError> {
        match &self.win_file.entry {
            WinFileEntry::File(bytes) => Ok((false, bytes.len())),
            WinFileEntry::Directory(_) => Ok((true, 0)),
        }
    }
}

impl WorkingWinFile {
    pub fn get_primary_key(&self) -> u128 {
        self.win_file().win_file_id.as_key()
    }

    pub fn get_secondary_key_name(&self) -> &String {
        &self.win_file().name
    }

    pub fn get_secondary_key_hierarchy(&self) -> &String {
        &self.win_file().hierarchy
    }

    pub fn get_secondary_key_full(&self) -> String {
        format!("{}{}", self.win_file().hierarchy, self.win_file().name)
    }

    pub fn new_root(time: DateTime<Utc>) -> Self {
        let security_descriptor = SecurityDescriptor::default().unwrap();

        Self {
            win_file: WinFile::<BytesMut>{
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
            }
        }
    }
}
