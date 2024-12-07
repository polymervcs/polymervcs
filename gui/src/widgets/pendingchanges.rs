use iced::{alignment::Vertical, widget::{button, column, row, text, text_input}, Task, Element};

use crate::{pvcsmessage::PVCSGUIMessage, views::workspace::WorkspaceMessage};

#[derive(Debug, Clone)]
pub enum PendingChangesMessage {
    CommentChanged(String),
}

#[derive(Debug, Clone)]
pub struct PendingChangesState {
    pub comment: String,
}

pub fn update(pending_changes_state: &PendingChangesState, msg: PendingChangesMessage) -> (PendingChangesState, Task<PVCSGUIMessage>) {
    let mut pending_changes_state = pending_changes_state.clone();

    match msg {
        PendingChangesMessage::CommentChanged(comment) => {
            pending_changes_state.comment = comment;
        },   
    }

    (pending_changes_state, Task::none())
}

pub fn view(state: &PendingChangesState) -> Element<PVCSGUIMessage> {
    let refresh_button = button(text("Refresh").align_y(Vertical::Center))
        .on_press(PVCSGUIMessage::Workspace(WorkspaceMessage::Refresh));
    
    let commit_button = button(text("Commit").align_y(Vertical::Center))
        .on_press(PVCSGUIMessage::Workspace(WorkspaceMessage::Commit));

    let comment_input: Element<_> = text_input("Comment", &state.comment)
        .on_input(|name| PVCSGUIMessage::Workspace(WorkspaceMessage::PendingChanges(PendingChangesMessage::CommentChanged(name))))
        .into();
    
    column![
        row![
            refresh_button, commit_button
        ],
        comment_input
    ]
    .padding(10)
    .into()
}