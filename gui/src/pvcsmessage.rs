use std::{fmt::Debug, sync::Arc};

use common::{db::{branch::Branch, user::UserId}, pvcserror::PVCSError, workspace::manytomany::pendingfile::PendingFile};
use iced::font;
use relative_path::RelativePathBuf;
use url::Url;

use crate::{views::{home, signin, workspace::{self}}, watcher::{ConfigEvent, WorkspaceWatcherEvent}};

#[derive(Debug, Clone)]
pub enum PVCSGUIMessage {
    None,
    Refresh,
    Server(ServerMessage),
    Workspace(WorkspaceMessage),
    
    ConfigEvent(ConfigEvent),
    WorkspaceWatcher(WorkspaceWatcherEvent),
    IconFontLoaded(Result<(), font::Error>),
    
    DbQuery(DbQuery),
    DbResult(DbResult),

    CreateWorkspace(CreateWorkspaceMessage),
    Commit(CommitMessage),
    Signin(SignInMessage),
    Signout(SignOutMessage),

    View(ViewMessage),
}

#[derive(Debug, Clone)]
pub enum SignInMessage {
    SignIn{ email: String, password: String },
    InProgress,
    Result(Result<(), Arc<PVCSError>>)
}

#[derive(Debug, Clone)]
pub enum SignOutMessage {
    SignOut,
    InProgress,
    Result(Result<(), Arc<PVCSError>>)
}

#[derive(Debug, Clone)]
pub enum ServerMessage {
    Add{ repo_url: Url, user_id: UserId,},
    Remove{ repo_url: Url, user_id: UserId },
    Select{ repo_url: Url, user_id: UserId },
}

#[derive(Debug, Clone)]
pub enum WorkspaceMessage {
    Open{ workspace_dir: RelativePathBuf },
    Close, 
}

#[derive(Debug, Clone)]
pub enum ViewMessage {
    Home(home::Message),
    Signin(signin::Message),
    Workspace(workspace::Message),
}

#[derive(Debug, Clone)]
pub enum CreateWorkspaceMessage {
    CreateWorkspace{ repo_url: Url, user_id: UserId, name: String, dir: RelativePathBuf },
    InProgress,
    Result(Result<(), Arc<PVCSError>>)
}

#[derive(Debug, Clone)]
pub enum UndoMessage {
    Undo{ workspace_dir: RelativePathBuf },
    InProgress,
    Result(Result<(), Arc<PVCSError>>)
}

#[derive(Debug, Clone)]
pub enum CommitMessage {
    Commit{ comment: String, workspace_dir: RelativePathBuf },
    InProgress,
    Result(Result<(), Arc<PVCSError>>)
}

#[derive(Debug, Clone)]
pub enum DbQuery {
    GetBraches{ workspace_dir: RelativePathBuf },
    GetPendingFiles{ workspace_dir: RelativePathBuf },
    UpdatePendingFileSelection{ workspace_dir: RelativePathBuf, selected: bool, path: String },
    UndoPendingFiles{ workspace_dir: RelativePathBuf },

    GetPendingComment{ workspace_dir: RelativePathBuf, },
    UpdatePendingComment{ workspace_dir: RelativePathBuf, new_comment: String },

}

#[derive(Debug, Clone)]
pub enum DbResult {
    GetBraches(Result<GetBrachesResult, Arc<PVCSError>>),
    GetPendingFiles(Result<GetPendingFilesResult, Arc<PVCSError>>),
    UpdatePendingFileSelection(Result<(), Arc<PVCSError>>),
    Undo(Result<(), Arc<PVCSError>>),

    GetPendingComment(Result<String, Arc<PVCSError>>),
    UpdatePendingComment(Result<String, Arc<PVCSError>>),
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