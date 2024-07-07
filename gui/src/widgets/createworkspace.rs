use std::path::PathBuf;

use common::localconfig::serverconnection::ServerConnection;
use iced::{alignment::Vertical, widget::{button, column, row, text, text_input, Button}, Alignment, Element, Length};

use crate::vcguimessage::{CreateWorkspaceMessage, VCGUIMessage};

#[derive(Debug, Clone)]
pub struct CreateWorkspaceState {
    pub name: Option<String>,
    pub dir: Option<PathBuf>,
    pub server_connection: Option<ServerConnection>,
    pub view: CreateWorkspaceView,
}

#[derive(Debug, Clone)]
pub enum CreateWorkspaceView {
    Idle,
    InProgress,
    Error(String),
    Success,
}

pub fn create_workspace<'a>(state: CreateWorkspaceState) -> Element<'a, VCGUIMessage> {
    let repository_url = match state.server_connection {
        Some(server_connection) => server_connection.server_url.to_string(),
        None => "".to_owned(),
    };
    let repository_url_text = text(repository_url);
    
    let name_input: Element<_> = text_input("Workspace Name", state.name.as_ref().unwrap_or(&"".to_owned()))
        .on_input(|name| VCGUIMessage::CreateWorkspace(CreateWorkspaceMessage::Name(name)))
        .into();

    let path_text = text(state.dir.as_ref().unwrap_or(&PathBuf::new()).to_str().unwrap())
        .width(Length::Fill);

    let path_button = button(
        text("Choose Workspace Directory")
            .vertical_alignment(Vertical::Center),
    )
    .on_press( VCGUIMessage::CreateWorkspace(CreateWorkspaceMessage::Dir));

    let create_button_msg = if state.name.is_some() && state.dir.is_some() {
        Some(VCGUIMessage::CreateWorkspace(CreateWorkspaceMessage::Create))
    } else {
        None
    };

    let create_button: Button<_> = button(
        text("Create New Workspace").vertical_alignment(Vertical::Center),
    ).on_press_maybe(create_button_msg);     

    let col = column![
        row![repository_url_text]
            .align_items(Alignment::Center)
            .padding(10),
        row![path_text, path_button]
            .align_items(Alignment::Center)
            .padding(10),
        row![name_input, create_button]
            .align_items(Alignment::Center)
            .padding(10) 
    ];

    let col = match state.view {
        CreateWorkspaceView::Idle => col,
        CreateWorkspaceView::InProgress => col.push(text("Creating Workspace").vertical_alignment(Vertical::Center)),
        CreateWorkspaceView::Error(err) => col.push(text(err).vertical_alignment(Vertical::Center)),
        CreateWorkspaceView::Success => col.push(text("Created Workspace Successfully").vertical_alignment(Vertical::Center)),
    };        

    col.into()
}
