use std::path::PathBuf;

use common::{client::createworkspace::CreateWorkspaceArgs, localconfig::serverconnection::ServerConnection};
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
    
    CreateWorkspaceStateChange(CreateWorkspaceState),
    CreateWorkspace(CreateWorkspaceArgs),
    CloseWorkspace,
}