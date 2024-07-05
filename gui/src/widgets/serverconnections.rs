use common::localconfig::{localconfig, serverconnection::ServerConnection};
use iced::{widget::{button, pick_list, row, text}, Element};

pub struct ServerConnectionState {
    pub selected: Option<ServerConnection>
}

pub fn server_connection<Message>(
    state: &ServerConnectionState,
    on_server_connection_selected: impl Fn(ServerConnection) -> Message + 'static,
    on_server_connection_added: impl Fn() -> Message + 'static,
    on_server_connection_removed: impl Fn(Option<ServerConnection>) -> Message + 'static,
)  -> Element<'static, Message> 
where Message: Clone + 'static {
    let config = localconfig::read(&localconfig::path()).unwrap();
    let server_connections = config.server_connections.clone().into_iter().collect::<Vec<_>>();
    let list: Element<_> = pick_list(server_connections, state.selected.clone(), on_server_connection_selected)
        .placeholder("Servers")
        .into();
    
    row![
        list,
        button(text("+")).on_press((on_server_connection_added)()),
        button(text("-")).on_press((on_server_connection_removed)(state.selected.clone())),
    ]
    .padding(10)
    .into()
}
