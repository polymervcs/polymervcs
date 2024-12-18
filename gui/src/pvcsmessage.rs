use iced::font;

use crate::{ipc, views::{home, signin, workspace}};

#[derive(Debug, Clone)]
pub enum PVCSGUIMessage {
    LocalConfigReload,

    IconFontLoaded(Result<(), font::Error>),
    IPCEvent(ipc::IPCEvent),
    
    Home(home::Message),
    Signin(signin::Message),
    Workspace(workspace::Message),
}
