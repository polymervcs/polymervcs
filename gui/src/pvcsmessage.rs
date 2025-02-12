use std::{fmt::Debug, path::PathBuf, sync::Arc};

use common::{db::branch::Branch, pvcserror::PVCSError, workspace::manytomany::pendingfile::PendingFile};
use iced::font;

use crate::{views::{home, signin, workspace::{self}}, watcher::{ConfigEvent, WorkspaceEvent}};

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
}

#[derive(Debug, Clone)]
pub enum CreateWorkspaceMessage {
    InProgress,
    Result(Result<(), Arc<PVCSError>>)
}

#[derive(Debug, Clone)]
pub enum DbQuery {
    GetBraches{ workspace_dir: PathBuf },
    GetPendingFiles{ workspace_dir: PathBuf },
}

#[derive(Debug, Clone)]
pub enum DbResult {
    GetBraches(Result<GetBrachesResult, Arc<PVCSError>>),
    GetPendingFiles(Result<GetPendingFilesResult, Arc<PVCSError>>)
}

#[derive(Debug, Clone)]
pub enum GetBrachesResult {
    InProgress,
    GetBraches(Vec<Branch>),
}

#[derive(Debug, Clone)]
pub enum GetPendingFilesResult {
    InProgress,
    GetPendingFiles(Vec<PendingFile>),
}