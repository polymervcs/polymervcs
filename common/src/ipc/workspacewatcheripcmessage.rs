use std::path::PathBuf;

use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize)]
pub enum WorkspaceWatcherIPCMessage {
    Updated,
    Added(PathBuf),
}