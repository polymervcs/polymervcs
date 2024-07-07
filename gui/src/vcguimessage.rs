use std::path::PathBuf;

use common::localconfig::serverconnection::ServerConnection;
use iced::font;
use url::Url;

use crate::{ipc, views::{home::{HomeMessage, HomeModal}, workspace::{WorkspaceMessage, WorkspaceModal, WorkspaceTabId}}, widgets::{createworkspace::CreateWorkspaceMessage, login::LoginMessage, serverconnections::ServerConnectionMessage}};

#[derive(Debug, Clone)]
pub enum VCGUIMessage {
    None,

    IconFontLoaded(Result<(), font::Error>),
    IPCEvent(ipc::IPCEvent),
    
    CreateWorkspace(CreateWorkspaceMessage),
    ServerConnectionMessage(ServerConnectionMessage),
    Home(HomeMessage),
    Login(LoginMessage),
    Workspace(WorkspaceMessage),
}
