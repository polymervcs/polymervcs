use common::{db::user::UserId, localconfig::localconfig::LocalConfig};
use iced::{alignment::Vertical, widget::{button, pick_list, row, text}, Element, Length, Task};
use url::Url;

use crate::pvcsmessage::PVCSGUIMessage;

use super::createworkspace::CreateWorkspaceState;

#[derive(Debug, Clone)]
pub enum SessionMessage {
    Selected{ repo_url: Url, user_id: UserId },
    Added,
    Removed{ repo_url: Url, user_id: UserId },
}

#[derive(Debug, Clone, Default)]
pub struct ServerConnectionsState {
    pub user_id: UserId,
    pub selections: Vec<Url>,
    pub selected: Option<Url>,
}

pub fn update(create_workspace_state: CreateWorkspaceState, msg: SessionMessage) -> (CreateWorkspaceState, Task<PVCSGUIMessage>) {
    let mut state = create_workspace_state.clone();
    match msg {
        SessionMessage::Selected{ repo_url, user_id } => {
            let mut config = LocalConfig::read(&LocalConfig::path()).unwrap();
            let session = match config.sessions.get(&user_id) {
                Some(session) => Some((repo_url, user_id, session.clone())),
                None => None,
            };
            config.last_session = session;
            let _ = config.write(&LocalConfig::path());
        },
        SessionMessage::Added => {

        },
        SessionMessage::Removed{ repo_url, user_id } => {
            let mut config = LocalConfig::read(&LocalConfig::path()).unwrap();
            config.sessions.remove(&user_id);
            config.servers.get_mut(&user_id).and_then(|repo_urls| Some(repo_urls.remove(&repo_url)));
            config.last_session = None;

            let _ = config.write(&LocalConfig::path());
        },
    }

    (state, Task::none())
}

pub fn view(state: &ServerConnectionsState) -> Element<PVCSGUIMessage> {    
    let list: Element<_> = pick_list(
        state.selections.clone(), 
        state.selected.clone(),
        |selected| PVCSGUIMessage::ServerConnectionMessage(SessionMessage::Selected{ repo_url: selected, user_id: state.user_id }))
    .placeholder("Servers")
    .width(Length::Fill)
    .into();

    row![
        list,
        button(text("+").align_y(Vertical::Center))
            .on_press(PVCSGUIMessage::ServerConnectionMessage(SessionMessage::Added)),
        button(text("-").align_y(Vertical::Center))
            .on_press_maybe(state.selected.as_ref().map(|server_connection| PVCSGUIMessage::ServerConnectionMessage(SessionMessage::Removed{ repo_url: server_connection.clone(), user_id: state.user_id }))),
    ]
    .padding(10)
    .into()
}