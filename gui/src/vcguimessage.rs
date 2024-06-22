use std::path::PathBuf;

use iced::font;

use crate::ipc;

#[derive(Debug, Clone)]
pub enum VCGUIMessage {
    IconFontLoaded(Result<(), font::Error>),
    OpenWorkspace(PathBuf),

    IPCEvent(ipc::IPCEvent),
    CreateWorkspace(String, PathBuf),
}