use std::path::PathBuf;

use common::{client::createworkspace::CreateWorkspaceArgs, localconfig::{localconfig, serverconnection::ServerConnection}};
use iced::{alignment::Vertical, widget::{button, column, text, Component}, Element};
use iced_aw::modal;
use native_dialog::FileDialog;
use url::Url;

use crate::widgets::{createworkspace::{CreateWorkspace, CreateWorkspaceState}, login::Login, serverconnections::ServerConnections};

#[derive(Debug, Clone)]
pub enum Modal {
    None,
    CreateNewWorkspace(ServerConnection),
    AddServerConnection,
}

#[derive(Clone)]
pub enum Event {
    SetModal(Modal),
    
    ServerConnectionSelected(ServerConnection),
    ServerConnectionAdd,
    ServerConnectionRemove(Option<ServerConnection>),
    
    OpenWorkspace,
    CreateNewWorkspace(CreateWorkspaceArgs),
    Login(Url, String, String),

    CreateWorkspaceStateChange(CreateWorkspaceState),
}

pub struct Home<Message> { 
    modal: Modal,

    create_workspace_state: CreateWorkspaceState,

    on_server_connection_selected: Box<dyn Fn(ServerConnection) -> Message>,
    on_server_connection_removed: Box<dyn Fn(Option<ServerConnection>) -> Message>,
    
    on_open_workspace: Box<dyn Fn(PathBuf) -> Message>,
    on_create_workspace_state_change: Box<dyn Fn(CreateWorkspaceState) -> Message>,
    on_create_workspace: Box<dyn Fn(CreateWorkspaceArgs) -> Message>,
    on_login: Box<dyn Fn(Url, String, String) -> Message>,
}

impl<Message> Home<Message> {
    pub fn new(
        create_workspace_state: CreateWorkspaceState,
        on_server_connection_selected: impl Fn(ServerConnection) -> Message + 'static,
        on_server_connection_removed: impl Fn(Option<ServerConnection>) -> Message + 'static,
        on_open_workspace: impl Fn(PathBuf) -> Message + 'static,
        on_create_workspace_state_change: impl Fn(CreateWorkspaceState) -> Message + 'static,
        on_create_workspace: impl Fn(CreateWorkspaceArgs) -> Message + 'static,
        on_login: impl Fn(Url, String, String) -> Message + 'static,
    ) -> Self {
        Self { 
            create_workspace_state,
            on_server_connection_selected: Box::new(on_server_connection_selected),
            on_server_connection_removed: Box::new(on_server_connection_removed),
            on_open_workspace: Box::new(on_open_workspace),
            on_create_workspace_state_change: Box::new(on_create_workspace_state_change),
            on_create_workspace: Box::new(on_create_workspace),
            on_login: Box::new(on_login),

            modal: Modal::None,
        }
    }
}

impl<Message> Component<Message> for Home<Message> {
    type State = ();
    type Event = Event;

    fn update(&mut self, _state: &mut Self::State, event: Self::Event) -> Option<Message> {
        match event {
            Event::ServerConnectionSelected(server_connection) => {
                Some((self.on_server_connection_selected)(server_connection))
            },
            Event::ServerConnectionAdd => {
                self.modal = Modal::AddServerConnection;
                None
            },
            Event::ServerConnectionRemove(server_connection) => {
                Some((self.on_server_connection_removed)(server_connection))
            }
            Event::SetModal(modal) => {
                self.modal = modal;
                None
            },
            Event::OpenWorkspace => {
                let workspace_path = FileDialog::new()
                    .set_location("~")
                    .show_open_single_dir()
                    .unwrap();
                
                match workspace_path {
                    Some(workspace_path) =>{
                        self.modal = Modal::None;
                        Some((self.on_open_workspace)(workspace_path))
                    }
                    None => None,
                }
            }
            Event::CreateWorkspaceStateChange(state) => {
                Some((self.on_create_workspace_state_change)(state))
            },
            Event::CreateNewWorkspace(args) => {
                self.modal = Modal::None;
                Some((self.on_create_workspace)(args))
            },
            Event::Login(repo_url, email, password) => {
                self.modal = Modal::None;
                Some((self.on_login)(repo_url, email, password))
            },
        }
    }

    fn view(&self, _state: &Self::State) -> Element<Self::Event> {
        let last_server_connection = localconfig::read(&localconfig::path()).unwrap().last_server_connection;

        let open_workspace_button = button(text("Open Workspace")
            .vertical_alignment(Vertical::Center),
        ).on_press(Event::OpenWorkspace);

        let mut create_workspace_button = button(text("Create Workspace").vertical_alignment(Vertical::Center));
        if let Some(server_connection) = &last_server_connection {
            create_workspace_button = create_workspace_button.on_press(Event::SetModal(Modal::CreateNewWorkspace(server_connection.clone())));
        }

        let underlay: Element<_> = column![
            ServerConnections::new(
                last_server_connection,
                Event::ServerConnectionSelected,
                || Event::ServerConnectionAdd,
                Event::ServerConnectionRemove
            ),
            open_workspace_button,
            create_workspace_button,            
        ]
        .padding(10)
        .into();

        let overlay: Option<Element<Event>> = match &self.modal {
            Modal::None => None,
            Modal::AddServerConnection => Some(Login::new(Event::Login).into()),         
            Modal::CreateNewWorkspace(server_connection) =>{
                Some(CreateWorkspace::new(
                    self.create_workspace_state.clone(),
                    server_connection.clone(),
                    Event::CreateWorkspaceStateChange,
                    Event::CreateNewWorkspace).into(),

                )
            }, 
        };

        modal(underlay, overlay)
            .backdrop(Event::SetModal(Modal::None))
            .on_esc(Event::SetModal(Modal::None))
            .align_y(Vertical::Center)
            .into()
    }
}

impl<'a, Message> From<Home<Message>> for Element<'a, Message>
    where Message: 'a
{
    fn from(item: Home<Message>) -> Self {
        iced::widget::component(item)
    }
}
