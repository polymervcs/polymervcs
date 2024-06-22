use std::path::PathBuf;

use iced::font;

use crate::{ipc, widgets::modals::Modals};

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum TabId {
    Home,
    Repository,
    Branch,
    Settings,
}

#[derive(Debug, Clone)]
pub enum VCGUIMessage {
    IconFontLoaded(Result<(), font::Error>),
    
    OpenTab(TabId),
    CloseTab(TabId),

    SetModal(Modals),

    IPCEvent(ipc::IPCEvent),
    CreateWorkspace(String, PathBuf),
}