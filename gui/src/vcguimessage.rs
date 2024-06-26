use std::path::PathBuf;

use iced::font;
use url::Url;

use crate::ipc;

#[derive(Debug, Clone)]
pub enum VCGUIMessage {
    IconFontLoaded(Result<(), font::Error>),
    OpenWorkspace(PathBuf),

    IPCEvent(ipc::IPCEvent),
    CreateWorkspace(String, PathBuf, Url),
}