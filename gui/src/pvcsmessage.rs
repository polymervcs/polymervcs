use iced::font;

use crate::{ipc, views::{home, workspace}};

#[derive(Debug, Clone)]
pub enum PVCSGUIMessage {
    None,

    LocalConfigReload,

    IconFontLoaded(Result<(), font::Error>),
    IPCEvent(ipc::IPCEvent),
    
    Home(home::Message),
    Workspace(workspace::Message),
}
