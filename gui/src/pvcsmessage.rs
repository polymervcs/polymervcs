use iced::font;

use crate::{ipc, views::{home::HomeMessage, workspace::WorkspaceMessage}, widgets::{createworkspace::CreateWorkspaceMessage, signin::SigninMessage as SigninMessage, sessions::SessionMessage}};

#[derive(Debug, Clone)]
pub enum PVCSGUIMessage {
    None,

    IconFontLoaded(Result<(), font::Error>),
    IPCEvent(ipc::IPCEvent),
    
    CreateWorkspace(CreateWorkspaceMessage),
    ServerConnectionMessage(SessionMessage),
    Home(HomeMessage),
    Signin(SigninMessage),
    Workspace(WorkspaceMessage),
}
