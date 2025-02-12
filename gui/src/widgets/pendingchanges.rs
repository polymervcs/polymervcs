use std::{path::PathBuf, sync::Arc};

use common::{workspace::manytomany::pendingfile::PendingFile, workspace_db_path, WorkspaceDB, PVCSDB};
use iced::{alignment::Vertical, widget::{button, column, keyed_column, row, text, text_input}, Element, Task};

use crate::pvcsmessage::{DbQuery, PVCSGUIMessage};

#[derive(Debug, Clone)]
pub enum Message {
    CommentChanged(String),
    SetPendingChanges(Vec<PendingFile>),
    Refresh,
    Commit,
}

#[derive(Debug, Clone)]
pub enum Event {
    Refresh,
    Commit,
}

#[derive(Debug, Clone)]
pub struct PendingChanges {
    comment: String,
    added_files: Vec<String>,
}

impl PendingChanges {
    pub fn new(workspace_dir: &PathBuf) -> (Self, Task<PVCSGUIMessage>) {
        (
            Self {
                comment: "".to_string(),
                added_files: vec![],
            },
            Task::batch(vec![
                Task::done(PVCSGUIMessage::DbQuery(DbQuery::GetPendingFiles { workspace_dir: workspace_dir.clone() }))
            ])        
        )
    }

    pub fn update(&mut self, msg: Message) -> Option<Event> {
        match msg {
            Message::CommentChanged(comment) => {
                self.comment = comment;
                None
            },
            Message::Refresh => Some(Event::Refresh),
            Message::Commit => Some(Event::Commit),
            Message::SetPendingChanges(pending_files) => {
                for pending_file in pending_files {
                    self.added_files.push(pending_file.path);
                }
                None
            },   
        }
    }

    pub fn view(&self) -> Element<Message> {
        let refresh_button = button(text("Refresh").align_y(Vertical::Center))
            .on_press(Message::Refresh);
        
        let commit_button = button(text("Commit").align_y(Vertical::Center))
            .on_press(Message::Commit);

        let comment_input = text_input("Comment", &self.comment)
            .on_input(|name| Message::CommentChanged(name));
        
        let added_section = keyed_column(
            self.added_files.iter()
                .enumerate()
                .map(|(i, added)| { (i, text(added).into()) } )
        );

        column![
            row![
                refresh_button, commit_button
            ],
            comment_input,
            added_section,
        ]
        .padding(10)
        .into()
    }
}