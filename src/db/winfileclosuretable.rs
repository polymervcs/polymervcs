use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
pub struct WinFileClosureTable {
    pub closure_table_id: Uuid,
    pub parent: Uuid,
    pub child: Uuid,
    pub depth: u32,
}
