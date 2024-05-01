use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
pub struct WinFileHierarchy {
    pub win_file_id: Uuid,
    pub hierarchy: String,
}