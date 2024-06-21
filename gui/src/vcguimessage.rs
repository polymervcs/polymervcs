use std::path::PathBuf;

use iced::font;

use crate::{ipc, widgets::modals::Modals};

#[derive(Debug, Clone)]
pub enum VCGUIMessage {
    IconFontLoaded(Result<(), font::Error>),
    
    SetModal(Modals),

    IPCEvent(ipc::IPCEvent),

    CreateNewWorkspace((String, PathBuf)),
    NewWorkspaceNameChanged(String),
    NewWorkspacePathChange,
}