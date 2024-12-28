use std::sync::Arc;

use common::pvcserror::PVCSError;
use iced::font;

use crate::views::{home, signin, workspace};

#[derive(Debug, Clone)]
pub enum PVCSGUIMessage {
    LocalConfigReload,

    IconFontLoaded(Result<(), font::Error>),
    
    CreateWorkspace(CreateWorkspaceMessage),

    Home(home::Message),
    Signin(signin::Message),
    Workspace(workspace::Message),

    WorkspaceRefresh(WorkspaceRefreshMessage),
}

#[derive(Debug, Clone)]
pub enum CreateWorkspaceMessage {
    InProgress,
    Result(Result<(), Arc<PVCSError>>)
}

#[derive(Debug, Clone)]
pub enum WorkspaceRefreshMessage {
    InProgress,
    Result(Result<(), Arc<PVCSError>>)
}