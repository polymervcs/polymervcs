use std::path::PathBuf;

use common::workspace::manytomany::pendingfile::{PendindFileType, PendingFile};
use iced::{alignment::{Horizontal, Vertical}, widget::{button, checkbox, column, keyed_column, row, text, text_input}, Element, Padding, Task};

use crate::pvcsmessage::{CommitMessage, DbQuery, PVCSGUIMessage, UndoMessage};

#[derive(Debug, Clone)]
pub enum Message {
    PendingCommentChanged(String),
    SetPendingChanges(Vec<PendingFile>),
    SetPendingComment(String),
    Refresh,
    Undo(UndoMessage),
    Commit(CommitMessage),
    Select(bool, String),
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
        path: String,
    }
}

#[derive(Debug, Clone)]
pub struct PendingChanges {
    workspace_dir: PathBuf,
    comment: String,
    selected_file: Option<usize>,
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
                selected_file: None,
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
            Message::PendingCommentChanged(comment) => Some(Event::UpdatePendingComment(comment)),
            Message::Refresh => Some(Event::Refresh),
            Message::SetPendingChanges(pending_files) => {
                        for pending_file in pending_files {
                            match pending_file.pending_file_type {
                                PendindFileType::Add => self.added_files.push(pending_file.clone()),
                                PendindFileType::Delete(file_id) => self.deleted_files.push(pending_file.clone()),
                                PendindFileType::Changed(file_id) => self.changed_files.push(pending_file.clone()),
                            }
                            self.all_files.push(pending_file);
                        }
                        None
                    },
            Message::SetPendingComment(comment) => {
                        self.comment = comment;
                        None
                    }
            Message::Commit(msg) => match msg {
                        CommitMessage::Commit { comment, workspace_dir } => Some(Event::Commit{ comment, workspace_dir }),
                        CommitMessage::InProgress => None,
                        CommitMessage::Result(_) => Some(Event::Refresh),
                    },
            Message::Select(selected, path) => Some(Event::PendingFileSelection{ workspace_dir: self.workspace_dir.clone(), selected, path }),
            Message::Undo(msg) => match msg {
                UndoMessage::Undo { workspace_dir, path } => Some(Event::PendingFileUndo {  workspace_dir, path }),
                UndoMessage::InProgress => None,
                UndoMessage::Result(_) => Some(Event::Refresh),
            }
        }
    }

    pub fn view(&self) -> Element<Message> {
        column![
            row![
                button(text("Refresh").align_y(Vertical::Center)).on_press(Message::Refresh),
                button(text("Commit").align_x(Horizontal::Right).align_y(Vertical::Center)).on_press(Message::Commit(CommitMessage::Commit { comment: self.comment.clone(), workspace_dir: self.workspace_dir.clone() }))
            ]
            .push_maybe(undo_button(&self.workspace_dir, &self.selected_file, &self.all_files))
            ,
            text_input("Comment", &self.comment).on_input(Message::PendingCommentChanged),
        ]
        .push_maybe(pending_files_group("Added:".to_owned(), &self.added_files))
        .push_maybe(pending_files_group("Deleted:".to_owned(), &self.deleted_files))
        .padding(10)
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

fn undo_button<'a>(workspace_dir: &PathBuf, selected_file: &Option<usize>, all_files: &Vec<PendingFile>) -> Option<Element<'a, Message>> {
    let Some(selected_file) = selected_file else {
        return None;
    };

    let Some(pending_file) = all_files.get(*selected_file) else {
        return None;
    };

    Some(button(text("Undo")
        .align_x(Horizontal::Left)
        .align_y(Vertical::Center))
        .on_press(Message::Undo(UndoMessage::Undo { workspace_dir: workspace_dir.clone(), path: pending_file.path.clone() })).into()
    )
}
