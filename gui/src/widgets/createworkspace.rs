use std::path::PathBuf;

use common::{auth::session::Session, client::createworkspace::{create_workspace, CreateWorkspaceArgs}, localconfig::{localconfig::*, repotype::RepoType}};
use iced::{alignment::Vertical, widget::{button, column, row, text, text_input, Button}, Alignment, Task, Element, Length};
use native_dialog::FileDialog;

use crate::{pvcsmessage::PVCSGUIMessage, View, PVCSGUI};

#[derive(Debug, Clone)]
pub enum CreateWorkspaceMessage {
    NameChange(String),
    PathButtonPressed,
    Create,
}

#[derive(Debug, Clone)]
pub struct CreateWorkspaceState {
    pub name: Option<String>,
    pub dir: Option<PathBuf>,
    pub session: Option<(RepoType, Session)>,
    pub view: CreateWorkspaceView,
}

#[derive(Debug, Clone)]
pub enum CreateWorkspaceView {
    Idle,
    InProgress,
    Error(String),
    Success,
}

pub fn update(vcgui: &mut PVCSGUI, msg: CreateWorkspaceMessage) -> Task<PVCSGUIMessage> {
    let View::Home(home_state) = &vcgui.active_view else {
        return Task::none();
    }; 

    match msg {
        CreateWorkspaceMessage::PathButtonPressed => {
            let mut home_state = home_state.clone();
            home_state.create_workspace_state.dir = FileDialog::new()
                .set_location("~")
                .show_open_single_dir()
                .unwrap();
            
            vcgui.active_view = View::Home(home_state);
            Task::none()
        },
        CreateWorkspaceMessage::NameChange(name) => {
            let mut home_state = home_state.clone();
            home_state.create_workspace_state.name = Some(name);                 
            vcgui.active_view = View::Home(home_state);
            Task::none()
        },
        CreateWorkspaceMessage::Create => {
            let (Some(dir), Some(name), Some((repo, _))) = (home_state.create_workspace_state.dir.clone(), home_state.create_workspace_state.name.clone(), home_state.create_workspace_state.session.clone()) else {
                return Task::none();
            };
            
            Task::perform(async move {
                let local_config = LocalConfig::read(&LocalConfig::path()).unwrap();
                if let Err(err) = create_workspace(&local_config, CreateWorkspaceArgs { dir, name, repo, }).await {
                    eprintln!("{:?}", err);
                } 
            }, |_| PVCSGUIMessage::None)
        },
    }
}

pub fn view(state: &CreateWorkspaceState) -> Element<PVCSGUIMessage> {
    let repository_url = match &state.session {
        Some((repository_url, _)) => repository_url.to_string(),
        None => "".to_string(),
    };
    let repository_url_text = text(repository_url);
    
    let name_input: Element<_> = text_input("Workspace Name", state.name.as_ref().unwrap_or(&"".to_owned()))
        .on_input(|name| PVCSGUIMessage::CreateWorkspace(CreateWorkspaceMessage::NameChange(name)))
        .into();

    let path_text  = state.dir.clone().map_or("".to_owned(), |dir| dir.to_str().unwrap().to_owned());
    let path_text = text(path_text)
        .width(Length::Fill);

    let path_button = button(
        text("Choose Workspace Directory")
            .align_y(Vertical::Center),
    )
    .on_press(PVCSGUIMessage::CreateWorkspace(CreateWorkspaceMessage::PathButtonPressed));

    let create_button_msg = if state.name.is_some() && state.dir.is_some() {
        Some(PVCSGUIMessage::CreateWorkspace(CreateWorkspaceMessage::Create))
    } else {
        None
    };

    let create_button: Button<_> = button(
        text("Create New Workspace").align_y(Vertical::Center),
    ).on_press_maybe(create_button_msg);     

    let col = column![
        row![repository_url_text]
            .align_y(Alignment::Center)
            .padding(10),
        row![path_text, path_button]
            .align_y(Alignment::Center)
            .padding(10),
        row![name_input, create_button]
            .align_y(Alignment::Center)
            .padding(10) 
    ];

    let col = match &state.view {
        CreateWorkspaceView::Idle => col,
        CreateWorkspaceView::InProgress => col.push(text("Creating Workspace").align_y(Vertical::Center)),
        CreateWorkspaceView::Error(err) => col.push(text(err).align_y(Vertical::Center)),
        CreateWorkspaceView::Success => col.push(text("Created Workspace Successfully").align_y(Vertical::Center)),
    };        

    col.into()
}
