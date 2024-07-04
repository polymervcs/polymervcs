use std::path::PathBuf;

use common::client::createworkspace::CreateWorkspaceArgs;
use iced::font;
use url::Url;

use crate::ipc;

#[derive(Debug, Clone)]
pub enum VCGUIMessage {
    None,

    IconFontLoaded(Result<(), font::Error>),
    OpenWorkspace(PathBuf),

    IPCEvent(ipc::IPCEvent),
    Login((Url, String, String)),
    CreateWorkspace(CreateWorkspaceArgs),
    CloseWorkspace,
}