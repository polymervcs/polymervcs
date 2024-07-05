use common::localconfig::{localconfig, serverconnection::ServerConnection};
use iced::{widget::{button, pick_list, row, text, Component}, Element};

#[derive(Clone)]
pub enum Event {
    ServerConnectionSelected(ServerConnection),
    ServerConnectionAdded,
    ServerConnectionRemoved(Option<ServerConnection>),
}

pub struct ServerConnections<Message> {
    selected: Option<ServerConnection>,
    on_server_connection_selected: Box<dyn Fn(ServerConnection) -> Message>,
    on_server_connection_added: Box<dyn Fn() -> Message>,
    on_server_connection_removed: Box<dyn Fn(Option<ServerConnection>) -> Message>,
}

impl<Message> ServerConnections<Message> {
    pub fn new(
        selected: Option<ServerConnection>,
        on_server_connection_selected: impl Fn(ServerConnection) -> Message + 'static,
        on_server_connection_added: impl Fn() -> Message + 'static,
        on_server_connection_removed: impl Fn(Option<ServerConnection>) -> Message + 'static,
    ) -> Self {        
        Self {
            selected,
            on_server_connection_selected: Box::new(on_server_connection_selected),
            on_server_connection_added: Box::new(on_server_connection_added),
            on_server_connection_removed: Box::new(on_server_connection_removed),
        }
    }
}

impl<Message> Component<Message> for ServerConnections<Message> {
    type State = ();
    type Event = Event;

    fn update(&mut self, _state: &mut Self::State, event: Self::Event) -> Option<Message> {
        match event {
            Event::ServerConnectionSelected(server_connection) => {
                self.selected = Some(server_connection.clone());
                Some((self.on_server_connection_selected)(server_connection))
            },
            Event::ServerConnectionAdded => Some((self.on_server_connection_added)()),
            Event::ServerConnectionRemoved(sc) => Some((self.on_server_connection_removed)(sc)),
        }
    }

    fn view(&self, _state: &Self::State) -> Element<Self::Event> {
        let config = localconfig::read(&localconfig::path()).unwrap();
        let server_connections = config.server_connections.clone().into_iter().collect::<Vec<_>>();
        let list: Element<_> = pick_list(server_connections, self.selected.clone(), Event::ServerConnectionSelected)
            .placeholder("Servers")
            .into();
        
        row![
            list,
            button(text("+")).on_press(Event::ServerConnectionAdded),
            button(text("-")).on_press(Event::ServerConnectionRemoved(self.selected.clone())),
        ]
        .padding(10)
        .into()
    }
}

impl<'a, Message> From<ServerConnections<Message>> for Element<'a, Message>
    where Message: 'a
{
    fn from(component: ServerConnections<Message>) -> Self {
        iced::widget::component(component)
    }
}
