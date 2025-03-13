use std::path::PathBuf;

use common::{pvcserror::PVCSError, workspace::manytomany::pendingfile::{PendindFileType, PendingFile}};
use iced::{alignment::{Horizontal, Vertical}, widget::{button, checkbox, column, container, keyed_column, row, text, text_input}, Element, Padding, Task};

use crate::pvcsmessage::{CommitMessage, DbQuery, GetPendingCommentResult, GetPendingFilesResult, PVCSGUIMessage, UndoMessage, UpdatePendingCommentResult, UpdatePendingFileSelectionResult};

#[derive(Debug, Clone)]
pub enum Message {
    //UI
    PendingCommentChanged(String),
    Refresh,
    Undo(UndoMessage),
    Commit(CommitMessage),
    Select(bool, String),
    
    //DB
    GetPendingChangesResult(GetPendingFilesResult),
    GetPendingCommentResult(GetPendingCommentResult),
    UpdatePendingCommentResult(UpdatePendingCommentResult),
    UpdatePendingFileSelectionResult(UpdatePendingFileSelectionResult),
}

#[derive(Debug, Clone)]
pub enum Event {
    Refresh,
    UpdatePendingComment(String),
    Commit {
        comment: String,
        workspace_dir: PathBuf,
    },
    PendingFileSelection{
        workspace_dir: PathBuf,
        selected: bool,
        path: String,
    },
    PendingFileUndo {
        workspace_dir: PathBuf,
    },
    ServerError,
}

#[derive(Debug, Clone)]
pub struct PendingChanges {
    workspace_dir: PathBuf,
    comment: String,
    all_files: Vec<PendingFile>,
    added_files: Vec<PendingFile>,
    deleted_files: Vec<PendingFile>,
    changed_files: Vec<PendingFile>,
}

impl PendingChanges {
    pub fn new(workspace_dir: &PathBuf) -> (Self, Task<PVCSGUIMessage>) {
        (
            Self {
                workspace_dir: workspace_dir.clone(),
                comment: "".to_string(),
                all_files: vec![],                
                added_files: vec![],
                deleted_files: vec![],
                changed_files: vec![],
            },
            Task::batch(vec![
                Task::done(PVCSGUIMessage::DbQuery(DbQuery::GetPendingFiles { workspace_dir: workspace_dir.clone() })),
                Task::done(PVCSGUIMessage::DbQuery(DbQuery::GetPendingComment { workspace_dir: workspace_dir.clone() }))
            ])        
        )
    }

    pub fn update(&mut self, msg: Message) -> Option<Event> {
        match msg {
            Message::PendingCommentChanged(comment) => {
                self.comment = comment.clone();
                Some(Event::UpdatePendingComment(comment))
            },
            Message::Refresh => Some(Event::Refresh),
            Message::GetPendingChangesResult(msg) => match msg {
                GetPendingFilesResult::InProgress => None,
                GetPendingFilesResult::GetPendingFiles(pending_files) => {
                    for pending_file in pending_files {
                        match pending_file.pending_file_type {
                            PendindFileType::Add => self.added_files.push(pending_file.clone()),
                            PendindFileType::Delete(_) => self.deleted_files.push(pending_file.clone()),
                            PendindFileType::Changed(_) => self.changed_files.push(pending_file.clone()),
                            PendindFileType::Renamed(_) => {},
                            PendindFileType::RenamedAndChanged(file_id) => {},
                        }
                        self.all_files.push(pending_file);
                    }
                    None
                },
                GetPendingFilesResult::Error(error) => match *error {
                    PVCSError::ReqwestError(_) => Some(Event::ServerError),
                    _ => None,
                },
            },
            Message::GetPendingCommentResult(msg) => match msg {
                GetPendingCommentResult::InProgress => None,
                GetPendingCommentResult::GetPendingComment(comment) => {
                    self.comment = comment;
                    None
                },
                GetPendingCommentResult::Error(error) => match *error {
                    PVCSError::ReqwestError(_) => Some(Event::ServerError),
                    _ => None,
                },
            },
            Message::UpdatePendingCommentResult(msg) => match msg {
                UpdatePendingCommentResult::InProgress => None,
                UpdatePendingCommentResult::Result(res) => match res {
                    Ok(_) => None,
                    Err(err) => {
                        eprintln!("{:?}", err);
                        None
                    },
                }
            },
            Message::Commit(msg) => match msg {
                CommitMessage::Commit { comment, workspace_dir } => Some(Event::Commit{ comment, workspace_dir }),
                CommitMessage::InProgress => None,
                CommitMessage::Result(_) => Some(Event::Refresh),
            },
            Message::Select(selected, path) => Some(Event::PendingFileSelection{ workspace_dir: self.workspace_dir.clone(), selected, path }),
            Message::Undo(msg) => match msg {
                UndoMessage::Undo { workspace_dir } => Some(Event::PendingFileUndo {  workspace_dir }),
                UndoMessage::InProgress => None,
                UndoMessage::UndoResult(_) => Some(Event::Refresh),
            },
            Message::UpdatePendingFileSelectionResult(msg) => match msg {
                UpdatePendingFileSelectionResult::InProgress => None,
                UpdatePendingFileSelectionResult::Result(res) => match res {
                    Ok(_) => None,
                    Err(err) => {
                        eprintln!("{:?}", err);
                        None
                    },
                },
            }
        }
    }

    pub fn view(&self) -> Element<Message> {
        column![
            row![
                button(text("Refresh").align_y(Vertical::Center)).on_press(Message::Refresh),
                button(text("Commit").align_x(Horizontal::Right).align_y(Vertical::Center)).on_press(Message::Commit(CommitMessage::Commit { comment: self.comment.clone(), workspace_dir: self.workspace_dir.clone() })),                
                button(text("Undo").align_y(Vertical::Center)).on_press(Message::Undo(UndoMessage::Undo { workspace_dir: self.workspace_dir.clone() })),
            ].spacing(10).padding(5),
            container(
                text_input("Comment", &self.comment).on_input(Message::PendingCommentChanged)
            ).padding(5)
            ,
        ]
        .push_maybe(pending_files_group("Changed:".to_owned(), &self.changed_files))
        .push_maybe(pending_files_group("Added:".to_owned(), &self.added_files))
        .push_maybe(pending_files_group("Deleted:".to_owned(), &self.deleted_files))
        .padding(5)
        .into()
    }
}

fn pending_files_group(group_name: String, pending_files: &Vec<PendingFile>) -> Option<Element<Message>> {
    if pending_files.is_empty() {
        None
    } else {
        Some(column![
            text(group_name),
            keyed_column(
                pending_files.iter()
                    .enumerate()
                    .map(|(i, pending_file)| {
                        (i, row![
                            checkbox(&pending_file.path, pending_file.selected).on_toggle(|selected| Message::Select(selected, pending_file.path.clone()))
                        ].into())
                    })
            ).padding(Padding::ZERO.left(20))
        
        ].into())
    }     
}
