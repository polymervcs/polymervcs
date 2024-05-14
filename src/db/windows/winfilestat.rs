use chrono::{DateTime, Utc};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
pub struct WinFileStat {
    pub attributes: u32,                 //attr
    pub creation_time: DateTime<Utc>,    //ctime
    pub last_access_time: DateTime<Utc>, //atime
    pub last_write_time: DateTime<Utc>,  //mtime
    pub security_descriptor: String,
    pub pending_delete: bool,
}

