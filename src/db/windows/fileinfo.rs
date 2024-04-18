use std::time::SystemTime;

use serde::{Deserialize, Serialize};


#[derive(Serialize, Deserialize, PartialEq, Debug)]
pub struct FileInfo {
    attributes: u32, //winnt::FILE_ATTRIBUTE_NORMAL
    creation_time: SystemTime,
    last_access_time: SystemTime,
    last_write_time: SystemTime,
    file_size: u64,
    number_of_links: u32,
}