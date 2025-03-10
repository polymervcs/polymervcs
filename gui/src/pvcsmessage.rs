use std::{fmt::Debug, path::PathBuf, sync::Arc};

use common::{db::{branch::Branch, commit::Commit, user::UserId}, pvcserror::PVCSError, workspace::manytomany::pendingfile::PendingFile};
use iced::font;
use url::Url;

use crate::{views::{home, signin, workspace::{self}}, watcher::{ConfigEvent, WorkspaceWatcherEvent, WorkspaceWatcherMessage}};

#[derive(Debug, Clone)]
pub enum PVCSGUIMessage {
    None,
    Refresh,
    Server(ServerMessage),
    Workspace(WorkspaceMessage),
    
    ConfigEvent(ConfigEvent),
    WorkspaceWatcherMessage(WorkspaceWatcherMessage),
    WorkspaceWatcherEvent(WorkspaceWatcherEvent),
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
    Open{ workspace_dir: PathBuf },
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
    CreateWorkspace{ repo_url: Url, user_id: UserId, name: String, dir: PathBuf },
    InProgress,
    Result(Result<(), Arc<PVCSError>>)
}

#[derive(Debug, Clone)]
pub enum UndoMessage {
    Undo{ workspace_dir: PathBuf },
    InProgress,
    Result(Result<(), Arc<PVCSError>>)
}

#[derive(Debug, Clone)]
pub enum CommitMessage {
    Commit{ comment: String, workspace_dir: PathBuf },
    InProgress,
    Result(Result<(), Arc<PVCSError>>)
}

#[derive(Debug, Clone)]
pub enum DbQuery {
    GetCommits{ workspace_dir: PathBuf },
    GetBraches{ workspace_dir: PathBuf },
    GetPendingFiles{ workspace_dir: PathBuf },
    UpdatePendingFileSelection{ workspace_dir: PathBuf, selected: bool, path: String },
    UndoPendingFiles{ workspace_dir: PathBuf },

    GetPendingComment{ workspace_dir: PathBuf, },
    UpdatePendingComment{ workspace_dir: PathBuf, new_comment: String },

}

#[derive(Debug, Clone)]
pub enum DbResult {
    GetBraches(Result<GetBrachesResult, Arc<PVCSError>>),
    GetCommits(Result<GetCommitsResult, Arc<PVCSError>>),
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
pub enum GetCommitsResult {
    InProgress,
    GetCommits(Vec<Commit>),
}

#[derive(Debug, Clone)]
pub enum GetPendingFilesResult {
    InProgress,
    GetPendingFiles(Vec<PendingFile>),
}