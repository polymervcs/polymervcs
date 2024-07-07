use common::localconfig::{localconfig, serverconnection::ServerConnection};
use iced::{widget::{button, pick_list, row, text}, Command, Element};

use crate::{vcguimessage::VCGUIMessage, View, VCGUI};

#[derive(Debug, Clone)]
pub enum ServerConnectionMessage {
    Selected(ServerConnection),
    Added,
    Removed(Option<ServerConnection>),
}

#[derive(Debug, Clone)]
pub struct ServerConnectionsState {
    pub selections: Vec<ServerConnection>,
    pub selected: Option<ServerConnection>,
}

pub fn update(vcgui: &mut VCGUI, msg: ServerConnectionMessage) -> Command<VCGUIMessage> {
    let View::Home(home_state) = &vcgui.active_view else {
        return Command::none();
    };

    match msg {
        ServerConnectionMessage::Selected(server_connection) => {
            let mut config = localconfig::read(&localconfig::path()).unwrap();
            config.last_server_connection = Some(server_connection.clone());
            let _ = localconfig::write(&localconfig::path(), &config);

            let mut home_state = home_state.clone();
            home_state.create_workspace_state.server_connection = Some(server_connection);
            vcgui.active_view = View::Home(home_state);
        },
        ServerConnectionMessage::Added => todo!(),
        ServerConnectionMessage::Removed(_) => todo!(),
    }

    Command::none()
}

pub fn view(state: &ServerConnectionsState) -> Element<'static, VCGUIMessage> {
    let list: Element<_> = pick_list(
        state.selections.clone(), 
        state.selected.clone(),
        |selected| VCGUIMessage::ServerConnectionMessage(ServerConnectionMessage::Selected(selected)))
    .placeholder("Servers")
    .into();
    
    row![
        list,
        button(text("+")).on_press(VCGUIMessage::ServerConnectionMessage(ServerConnectionMessage::Added)),
        button(text("-")).on_press(VCGUIMessage::ServerConnectionMessage(ServerConnectionMessage::Removed(state.selected.clone()))),
    ]
    .padding(10)
    .into()
}