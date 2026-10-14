use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub enum MergeTool {
    BeyondCompare,
    Custom {
        exec: String,
    },
}
