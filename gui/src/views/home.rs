use common::localconfig::{localconfig, serverconnection::ServerConnection};
use iced::{alignment::Vertical, widget::{button, column, text}, Element};
use iced_aw::modal;

use crate::{vcguimessage::{HomeMessage, VCGUIMessage}, widgets::{createworkspace::{create_workspace, CreateWorkspaceState}, login::{login, LoginState}, serverconnections::{server_connections, ServerConnectionsState}}};

#[derive(Debug, Clone)]
pub enum HomeModal {
    None,
    CreateNewWorkspace(ServerConnection),
    AddServerConnection,
}

pub struct HomeState { 
    pub modal: HomeModal,
    pub login_state: LoginState,
    pub server_connections_state: ServerConnectionsState,
    pub create_workspace_state: CreateWorkspaceState,
}


pub fn home<'a>(state: HomeState) -> Element<'a, VCGUIMessage> {
    let last_server_connection = localconfig::read(&localconfig::path()).unwrap().last_server_connection;

    let open_workspace_button = button(text("Open Workspace")
        .vertical_alignment(Vertical::Center),
    ).on_press(VCGUIMessage::Home(HomeMessage::OpenWorkspace));

    let mut create_workspace_button = button(text("Create Workspace").vertical_alignment(Vertical::Center));
    if let Some(server_connection) = &last_server_connection {
        create_workspace_button = create_workspace_button.on_press(VCGUIMessage::Home(HomeMessage::SetModal(HomeModal::CreateNewWorkspace(server_connection.clone()))));
    }

    let underlay: Element<_> = column![
        server_connections(state.server_connections_state),
        open_workspace_button,
        create_workspace_button,            
    ]
    .padding(10)
    .into();

    let overlay = match &state.modal {
        HomeModal::None => None,
        HomeModal::AddServerConnection => Some(login(state.login_state)),         
        HomeModal::CreateNewWorkspace(server_connection) =>{
            Some(create_workspace(state.create_workspace_state))
        }, 
    };

    modal(underlay, overlay)
        .backdrop(VCGUIMessage::Home(HomeMessage::SetModal(HomeModal::None)))
        .on_esc(VCGUIMessage::Home(HomeMessage::SetModal(HomeModal::None)))
        .align_y(Vertical::Center)
        .into()
}
