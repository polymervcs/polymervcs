use std::path::PathBuf;

use common::localconfig::serverconnection::ServerConnection;
use iced::font;
use url::Url;

use crate::{ipc, views::{home::HomeModal, workspace::{WorkspaceModal, WorkspaceTabId}}};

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


#[derive(Debug, Clone)]
pub enum HomeMessage {
    SetModal(HomeModal),
    OpenWorkspace,
}

#[derive(Debug, Clone)]
pub enum CreateWorkspaceMessage {
    Name(String),
    Path(PathBuf),
    Dir,
    Create,
}

#[derive(Debug, Clone)]
pub enum ServerConnectionMessage {
    Selected(ServerConnection),
    Added,
    Removed(Option<ServerConnection>),
}

#[derive(Debug, Clone)]
pub enum LoginMessage {
    RepositoryUrlChange(String),
    EmailChange(String),
    PassowrdChange(String),
    LoginButtonPressed {
        repository_url: Url,
        email: String,
        password: String,
    },
}

#[derive(Debug, Clone)]
pub enum WorkspaceMessage {
    SetModal(WorkspaceModal),
    OpenTab(WorkspaceTabId),
    CloseTab(WorkspaceTabId),
    Close,
}