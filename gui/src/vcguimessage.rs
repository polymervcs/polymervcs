use std::path::PathBuf;

use common::localconfig::serverconnection::ServerConnection;
use iced::font;
use url::Url;

use crate::{ipc, widgets::createworkspace::CreateWorkspaceState};

#[derive(Debug, Clone)]
pub enum VCGUIMessage {
    None,

    IconFontLoaded(Result<(), font::Error>),
    OpenWorkspace(PathBuf),

    IPCEvent(ipc::IPCEvent),
    
    ServerConnectionSelected(ServerConnection),
    ServerConnectionRemoved(Option<ServerConnection>),
    
    Login(Url, String, String),
    
    CreateWorkspace(CreateWorkspace),
    CloseWorkspace,
}

#[derive(Debug, Clone)]
pub enum CreateWorkspace {
    Name(String),
    Path(PathBuf),
    Dir,
    Create,
}