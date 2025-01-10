use std::sync::Arc;

use common::pvcserror::PVCSError;
use iced::font;

use crate::{views::{home, signin, workspace}, watcher::{ConfigEvent, WorkspaceEvent}};

#[derive(Debug, Clone)]
pub enum PVCSGUIMessage {
    None,

    ConfigEvent(ConfigEvent),
    WorkspaceEvent(WorkspaceEvent),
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