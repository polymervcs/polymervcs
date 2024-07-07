use std::path::PathBuf;

use common::{client::createworkspace::{create_workspace, CreateWorkspaceArgs}, localconfig::serverconnection::ServerConnection};
use iced::{alignment::Vertical, widget::{button, column, row, text, text_input, Button}, Alignment, Command, Element, Length};
use native_dialog::FileDialog;

use crate::{vcguimessage::VCGUIMessage, View, VCGUI};

#[derive(Debug, Clone)]
pub enum CreateWorkspaceMessage {
    Name(String),
    Path(PathBuf),
    Dir,
    Create,
}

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

pub fn update(vcgui: &mut VCGUI, msg: CreateWorkspaceMessage) -> Command<VCGUIMessage> {
    let View::Home(home_state) = &vcgui.active_view else {
        return Command::none();
    }; 

    match msg {
        CreateWorkspaceMessage::Dir => {
            let mut home_state = home_state.clone();
            home_state.create_workspace_state.dir = FileDialog::new()
                .set_location("~")
                .show_open_single_dir()
                .unwrap();
            
            vcgui.active_view = View::Home(home_state);
            Command::none()
        },
        CreateWorkspaceMessage::Name(name) => {
            let mut home_state = home_state.clone();
            home_state.create_workspace_state.name = Some(name);                 
            vcgui.active_view = View::Home(home_state);
            Command::none()
        },
        CreateWorkspaceMessage::Path(dir) => {
            let mut home_state = home_state.clone();
            home_state.create_workspace_state.dir = Some(dir);                 
            vcgui.active_view = View::Home(home_state);
            Command::none()
        },
        CreateWorkspaceMessage::Create => {
            let (Some(dir), Some(name), Some(server_connection)) = (home_state.create_workspace_state.dir.clone(), home_state.create_workspace_state.name.clone(), home_state.create_workspace_state.server_connection.clone()) else {
                return Command::none();
            };
            
            let repo_url = server_connection.server_url;
            Command::perform(async move {
                if let Err(err) = create_workspace(CreateWorkspaceArgs { dir, name, repo_url, }).await {
                    eprintln!("{:?}", err);
                } 
            }, |_| VCGUIMessage::None)
        },
    }
}

pub fn view(state: &CreateWorkspaceState) -> Element<'static, VCGUIMessage> {
    let repository_url = match &state.server_connection {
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

    let col = match &state.view {
        CreateWorkspaceView::Idle => col,
        CreateWorkspaceView::InProgress => col.push(text("Creating Workspace").vertical_alignment(Vertical::Center)),
        CreateWorkspaceView::Error(err) => col.push(text(err).vertical_alignment(Vertical::Center)),
        CreateWorkspaceView::Success => col.push(text("Created Workspace Successfully").vertical_alignment(Vertical::Center)),
    };        

    col.into()
}
