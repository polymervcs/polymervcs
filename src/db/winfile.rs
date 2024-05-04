use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::winfilestat::WinFileStat;

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
pub struct WinFile<T> {
    pub win_file_id: Uuid,
    pub name: String,
    pub hierarchy: String,

    pub stat: WinFileStat,
    pub entry: WinFileEntry<T>,
}

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
pub enum WinFileEntry<T> {
	File(T),
    Directory(WinFileDirectory),
}

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
pub struct WinFileDirectory { }
