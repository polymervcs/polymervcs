use iced::font;

use crate::{ipc, views::{home::HomeMessage, workspace::WorkspaceMessage}, widgets::{createworkspace::CreateWorkspaceMessage, signin::LoginMessage as SigninMessage, serverconnections::ServerConnectionMessage}};

#[derive(Debug, Clone)]
pub enum PVCSGUIMessage {
    None,

    IconFontLoaded(Result<(), font::Error>),
    IPCEvent(ipc::IPCEvent),
    
    CreateWorkspace(CreateWorkspaceMessage),
    ServerConnectionMessage(ServerConnectionMessage),
    Home(HomeMessage),
    Login(SigninMessage),
    Workspace(WorkspaceMessage),
}
