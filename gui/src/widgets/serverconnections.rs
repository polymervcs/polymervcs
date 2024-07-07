use common::localconfig::serverconnection::ServerConnection;
use iced::{widget::{button, pick_list, row, text}, Element};

use crate::vcguimessage::{ServerConnectionMessage, VCGUIMessage};

#[derive(Debug, Clone)]
pub struct ServerConnectionsState {
    pub selections: Vec<ServerConnection>,
    pub selected: Option<ServerConnection>,
}

pub fn server_connections(state: ServerConnectionsState) -> Element<'static, VCGUIMessage> {
    let list: Element<_> = pick_list(
        state.selections, 
        state.selected.clone(),
        |selected| VCGUIMessage::ServerConnectionMessage(ServerConnectionMessage::Selected(selected)))
    .placeholder("Servers")
    .into();
    
    row![
        list,
        button(text("+")).on_press(VCGUIMessage::ServerConnectionMessage(ServerConnectionMessage::Added)),
        button(text("-")).on_press(VCGUIMessage::ServerConnectionMessage(ServerConnectionMessage::Removed(state.selected))),
    ]
    .padding(10)
    .into()
}