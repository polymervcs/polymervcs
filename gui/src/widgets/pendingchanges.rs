use iced::{widget::{column, text_input}, Command, Element};

use crate::{vcguimessage::VCGUIMessage, views::workspace::WorkspaceMessage};

#[derive(Debug, Clone)]
pub enum PendingChangesMessage {
    CommentChanged(String),
}

#[derive(Debug, Clone)]
pub struct PendingChangesState {
    pub comment: String,
}

pub fn update(pending_changes_state: PendingChangesState, msg: PendingChangesMessage) -> (PendingChangesState, Command<VCGUIMessage>) {
    let mut pending_changes_state = pending_changes_state.clone();

    match msg {
        PendingChangesMessage::CommentChanged(comment) => {
            pending_changes_state.comment = comment;
        },    }


    (pending_changes_state, Command::none())
}

pub fn view(state: &PendingChangesState) -> Element<'static, VCGUIMessage> {
    let comment_input: Element<_> = text_input("Comment", &state.comment)
        .on_input(|name| VCGUIMessage::Workspace(WorkspaceMessage::PendingChanges(PendingChangesMessage::CommentChanged(name))))
        .into();
    
    column![
        comment_input
    ]
    .padding(10)
    .into()
}