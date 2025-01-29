use std::{path::PathBuf, sync::Arc};

use common::{db::branch::Branch, pvcserror::PVCSError};
use iced::font;

use crate::{views::{home, signin, workspace}, watcher::{ConfigEvent, WorkspaceEvent}};

#[derive(Debug, Clone)]
pub enum PVCSGUIMessage {
    None,

    ConfigEvent(ConfigEvent),
    WorkspaceEvent(WorkspaceEvent),
    IconFontLoaded(Result<(), font::Error>),
    
    DbQuery(DbQuery),
    DbResult(DbResult),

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

#[derive(Debug, Clone)]
pub enum DbQuery {
    GetBraches(PathBuf),
}

#[derive(Debug, Clone)]
pub enum DbResult {
    InProgress,

    GetBraches(Result<Vec<Branch>, Arc<PVCSError>>)
}