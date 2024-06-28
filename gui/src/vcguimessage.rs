use std::path::PathBuf;

use common::client::createworkspace::CreateWorkspaceArgs;
use iced::font;

use crate::ipc;

#[derive(Debug, Clone)]
pub enum VCGUIMessage {
    None,

    IconFontLoaded(Result<(), font::Error>),
    OpenWorkspace(PathBuf),

    IPCEvent(ipc::IPCEvent),
    CreateWorkspace(CreateWorkspaceArgs),
}