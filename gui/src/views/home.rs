use std::{collections::{HashMap, HashSet}, path::PathBuf};

use common::db::user::UserId;
use iced::{widget::{button, center, column, stack, text}, Element};
use native_dialog::FileDialog;
use url::Url;

use crate::widgets::{createworkspace::{self, CreateWorkspace}, serverconnections::{self, ServerConnections}};

#[derive(Debug, Clone)]
pub enum Message {
    OpenWorkspacePressed,
    CreateWorkspacePressed,
    
    CreateWorkspace(createworkspace::Message),
    ServerConnections(serverconnections::Message),
}


#[derive(Debug, Clone)]
pub enum Event {
    CreateWorkspace { repo_url: Url, user_id: UserId, name: String, dir: PathBuf },
    OpenWorkspace { dir: PathBuf, },

    AddServer{ repo_url: Url, user_id: UserId,},
    RemoveServer{ repo_url: Url, user_id: UserId },
    SelectServer{ repo_url: Url, user_id: UserId },
}

#[derive(Debug, Clone)]
pub enum HomeModal {
    CreateWorkspace,
    ServerConnections,
}

#[derive(Debug, Clone)]
pub struct Home { 
    pub modal: Option<HomeModal>,
    pub server_connections: ServerConnections,
    pub create_workspace: CreateWorkspace,
}

impl Home {
    pub fn new(repo_url: Url, user_id: UserId, last_workspace: Option<PathBuf>, servers: HashMap<UserId, HashSet<Url>>,) -> Self {
        let servers = servers.get(&user_id).cloned().unwrap_or_default(); 
        let modal = if last_workspace.is_some() { Some(HomeModal::ServerConnections) } else { Some(HomeModal::CreateWorkspace) };

        Self{
            modal,
            server_connections: ServerConnections::new(user_id, servers,),
            create_workspace: CreateWorkspace::new(repo_url, user_id)
        }  
    }

    pub fn update(&mut self, msg: Message) -> Option<Event> {    
        match msg {
            Message::OpenWorkspacePressed => {
                FileDialog::new()
                    .set_location("~")
                    .show_open_single_dir()
                    .unwrap()
                    .and_then(|dir| Some(Event::OpenWorkspace{ dir }))
            },
            Message::CreateWorkspace(msg) => {
                match self.create_workspace.update(msg) {
                    Some(event) => match event {
                        createworkspace::Event::Create{ repo_url, user_id, name, dir } => Some(Event::CreateWorkspace{ repo_url, user_id, name, dir }),
                    },
                    None => None,
                }                
            },
            Message::CreateWorkspacePressed => {
                self.modal = Some(HomeModal::CreateWorkspace);
                None
            },
            Message::ServerConnections(msg) => {
                match self.server_connections.update(msg) {
                    Some(event) => match event {
                        serverconnections::Event::Selected { repo_url, user_id } => Some(Event::SelectServer { repo_url, user_id }),
                        serverconnections::Event::AddPressed => {
                            self.modal = Some(HomeModal::ServerConnections);
                            None
                        },
                        serverconnections::Event::Removed { repo_url, user_id } => Some(Event::RemoveServer { repo_url, user_id }),
                        serverconnections::Event::AddServerUrlSubmit{ repo_url, user_id } => {
                            self.modal = None;  
                            Some(Event::AddServer{ repo_url, user_id })
                        },
                        serverconnections::Event::AddServerUrlBack => {
                            self.modal = None;
                            None
                        },
                    },
                    None => None,
                }
            },
        }
    }

    pub fn view(&self) -> Element<Message> {
        let open_workspace_button =
            button(text("Open Workspace"))
                .on_press(Message::OpenWorkspacePressed);
    
        let create_workspace_button =
            button(text("Create Workspace"))
                .on_press(Message::CreateWorkspacePressed);

        let underlay = center(
            column![
                self.server_connections.view().map(Message::ServerConnections),
                open_workspace_button,
                create_workspace_button,
            ]
        )
        .padding(20);
    
        let overlay = match &self.modal {
            Some(modal) => match modal {
                HomeModal::CreateWorkspace => Some(self.create_workspace.view().map(Message::CreateWorkspace)),
                HomeModal::ServerConnections => Some(self.server_connections.view_modal().map(Message::ServerConnections))
            },
            None => None,
        };

        stack![underlay]
            .push_maybe(overlay)
            .into()
    }
}
