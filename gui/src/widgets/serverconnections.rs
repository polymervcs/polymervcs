use common::localconfig::{localconfig, serverconnection::ServerConnection};
use iced::{alignment::Vertical, widget::{button, pick_list, row, text}, Command, Element};

use crate::{pvcsmessage::PVCSGUIMessage, View, VCGUI};

use super::createworkspace::CreateWorkspaceState;

#[derive(Debug, Clone)]
pub enum ServerConnectionMessage {
    Selected(ServerConnection),
    Added,
    Removed(ServerConnection),
}

#[derive(Debug, Clone)]
pub struct ServerConnectionsState {
    pub selections: Vec<ServerConnection>,
    pub selected: Option<ServerConnection>,
}

pub fn update(create_workspace_state: CreateWorkspaceState, msg: ServerConnectionMessage) -> (CreateWorkspaceState, Command<PVCSGUIMessage>) {
    let mut create_workspace_state = create_workspace_state.clone();
    match msg {
        ServerConnectionMessage::Selected(server_connection) => {
            let mut config = localconfig::read(&localconfig::path()).unwrap();
            config.last_server_connection = Some(server_connection.clone());
            let _ = localconfig::write(&localconfig::path(), &config);

            create_workspace_state.server_connection = Some(server_connection);
        },
        ServerConnectionMessage::Added => {

        },
        ServerConnectionMessage::Removed(server_connection) => {
            let mut config = localconfig::read(&localconfig::path()).unwrap();
            config.server_connections.remove(&server_connection);
            let _ = localconfig::write(&localconfig::path(), &config);

            create_workspace_state.server_connection = None;
        },
    }

    (create_workspace_state, Command::none())
}

pub fn view(state: &ServerConnectionsState) -> Element<'static, PVCSGUIMessage> {
    let list: Element<_> = pick_list(
        state.selections.clone(), 
        state.selected.clone(),
        |selected| PVCSGUIMessage::ServerConnectionMessage(ServerConnectionMessage::Selected(selected)))
    .placeholder("Servers")
    .into();

    row![
        list,
        button(text("+").vertical_alignment(Vertical::Center))
            .on_press(PVCSGUIMessage::ServerConnectionMessage(ServerConnectionMessage::Added)),
        button(text("-").vertical_alignment(Vertical::Center))
            .on_press_maybe(state.selected.as_ref().map(|server_connection| PVCSGUIMessage::ServerConnectionMessage(ServerConnectionMessage::Removed(server_connection.clone())))),
    ]
    .padding(10)
    .into()
}