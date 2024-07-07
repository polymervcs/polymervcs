use std::path::PathBuf;

use common::localconfig::serverconnection::{self, ServerConnection};
use iced::font;
use url::Url;

use crate::{ipc, views::home::HomeModal};

#[derive(Debug, Clone)]
pub enum VCGUIMessage {
    None,

    IconFontLoaded(Result<(), font::Error>),
    OpenWorkspace(PathBuf),

    IPCEvent(ipc::IPCEvent),
    
    CreateWorkspace(CreateWorkspaceMessage),
    ServerConnectionMessage(ServerConnectionMessage),
    Home(HomeMessage),
    Login(LoginMessage),

    CloseWorkspace,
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