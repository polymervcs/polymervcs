use common::localconfig::{localconfig::LocalConfig, repotype::RepoType};
use iced::{alignment::Vertical, widget::{button, pick_list, row, text}, Command, Element};

use crate::pvcsmessage::PVCSGUIMessage;

use super::createworkspace::CreateWorkspaceState;

#[derive(Debug, Clone)]
pub enum SessionMessage {
    Selected(RepoType),
    Added,
    Removed(RepoType),
}

#[derive(Debug, Clone)]
pub struct ServerConnectionsState {
    pub selections: Vec<RepoType>,
    pub selected: Option<RepoType>,
}

pub fn update(create_workspace_state: CreateWorkspaceState, msg: SessionMessage) -> (CreateWorkspaceState, Command<PVCSGUIMessage>) {
    let mut create_workspace_state = create_workspace_state.clone();
    match msg {
        SessionMessage::Selected(url) => {
            let mut config = LocalConfig::read(&LocalConfig::path()).unwrap();
            let session = match config.sessions.get(&url) {
                Some(session) => Some((url.clone(), session.clone())),
                None => None,
            };
            config.last_session = session.clone();
            let _ = config.write(&LocalConfig::path());

            create_workspace_state.session = session;
        },
        SessionMessage::Added => {

        },
        SessionMessage::Removed(url) => {
            let mut config = LocalConfig::read(&LocalConfig::path()).unwrap();
            config.sessions.remove(&url);
            let _ = config.write(&LocalConfig::path());

            create_workspace_state.session = None;
        },
    }

    (create_workspace_state, Command::none())
}

pub fn view(state: &ServerConnectionsState) -> Element<'static, PVCSGUIMessage> {    
    
    let list: Element<_> = pick_list(
        state.selections.clone(), 
        state.selected.clone(),
        |selected| PVCSGUIMessage::ServerConnectionMessage(SessionMessage::Selected(selected)))
    .placeholder("Servers")
    .into();

    row![
        list,
        button(text("+").vertical_alignment(Vertical::Center))
            .on_press(PVCSGUIMessage::ServerConnectionMessage(SessionMessage::Added)),
        button(text("-").vertical_alignment(Vertical::Center))
            .on_press_maybe(state.selected.as_ref().map(|server_connection| PVCSGUIMessage::ServerConnectionMessage(SessionMessage::Removed(server_connection.clone())))),
    ]
    .padding(10)
    .into()
}