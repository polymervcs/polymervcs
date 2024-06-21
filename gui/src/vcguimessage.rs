use std::path::PathBuf;

use crate::ipc;

#[derive(Debug, Clone)]
pub enum VCGUIMessage {
    IPCEvent(ipc::IPCEvent),

    CreateNewWorkspace((String, PathBuf)),
    NewWorkspaceNameChanged(String),
    NewWorkspacePathChange,
}