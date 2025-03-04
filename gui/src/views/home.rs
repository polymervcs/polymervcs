use std::collections::{HashMap, HashSet};

use common::db::user::UserId;
use iced::{widget::{button, center, column, row, stack, text}, Element, Task};
use iced_fonts::Bootstrap;
use relative_path::RelativePathBuf;
use url::Url;

use crate::{pvcsmessage::{CreateWorkspaceMessage, PVCSGUIMessage, ServerMessage, SignOutMessage, WorkspaceMessage}, widgets::{createworkspace::{self, CreateWorkspace}, serverconnections::{self, ServerConnections}}};

#[derive(Debug, Clone)]
pub enum Message {
    OpenWorkspacePressed,
    CreateWorkspacePressed,
    SignOutPressed,
    
    CreateWorkspace(CreateWorkspaceMessage),
    CreateWorkspaceModal(createworkspace::Message),
    
    ServerConnectionsModal(serverconnections::Message),
}

#[derive(Debug, Clone)]
pub enum HomeModal {
    CreateWorkspace,
    ServerConnections,
}

#[derive(Debug, Clone)]
pub struct Home { 
    pub user_id: UserId,
    pub servers: HashSet<Url>,
    pub server_connections: ServerConnections,
    pub create_workspace: CreateWorkspace,
    
    pub modal: Option<HomeModal>,
    pub selected: Option<Url>,
}

impl Home {
    pub fn new(user_id: UserId, _last_workspace: Option<RelativePathBuf>, servers: HashMap<UserId, HashSet<Url>>, selected: Option<Url>,) -> Self {
        let servers = servers.get(&user_id).cloned().unwrap_or_default(); 
        let modal = None;
        // let modal = if selected.is_some() {
        //     Some(HomeModal::ServerConnections)
        // } else { 
        //     None   
        // };

        Self{
            user_id,
            servers: servers.clone(),
            server_connections: ServerConnections::new(user_id, servers, selected.clone()),
            create_workspace: CreateWorkspace::new(selected.clone(), user_id),
            
            modal,
            selected,
        }  
    }

    pub fn update(&mut self, msg: Message) -> Task<PVCSGUIMessage> {    
        match msg {
            Message::OpenWorkspacePressed => {
                match rfd::FileDialog::new()
                    .set_directory("~")
                    .set_title("Open a Workspace")
                    .pick_folder() {
                        Some(workspace_dir) => {
                            let workspace_dir = RelativePathBuf::from_path(workspace_dir).unwrap();
                            Task::done(PVCSGUIMessage::Workspace(WorkspaceMessage::Open { workspace_dir }))
                        },
                        None => Task::none(),
                    }
            },
            Message::CreateWorkspace(msg) => {
                match self.create_workspace.update(createworkspace::Message::CreateWorkspace(msg)) {
                    Some(event) => match event {
                        createworkspace::Event::CreateWorkspace { repo_url, user_id, name, dir } => {
                            let dir  = RelativePathBuf::from_path(dir).unwrap();
                            Task::done(PVCSGUIMessage::CreateWorkspace(CreateWorkspaceMessage::CreateWorkspace { repo_url, user_id, name, dir }))
                        },
                        createworkspace::Event::Back => {
                            self.modal = None;
                            Task::none()
                        },
                    },
                    None => Task::none(),
                }                
            },
            Message::CreateWorkspacePressed => {
                self.modal = Some(HomeModal::CreateWorkspace);
                Task::none()
            },
            Message::SignOutPressed => {
                Task::done(PVCSGUIMessage::Signout(SignOutMessage::SignOut))
            }
            Message::ServerConnectionsModal(msg) => {
                match self.server_connections.update(msg) {
                    Some(event) => match event {
                        serverconnections::Event::Selected{ repo_url }=> {
                            self.selected = Some(repo_url.clone());
                            self.server_connections = ServerConnections::new(self.user_id, self.servers.clone(), self.selected.clone());
                            Task::done(PVCSGUIMessage::Server(ServerMessage::Select{ repo_url, user_id: self.user_id.clone() }))
                        },
                        serverconnections::Event::AddPressed => {
                            self.modal = Some(HomeModal::ServerConnections);
                            Task::none()
                        },
                        serverconnections::Event::Removed { repo_url, user_id } => {
                            Task::done(PVCSGUIMessage::Server(ServerMessage::Remove { repo_url, user_id }))
                        },
                        serverconnections::Event::AddServerUrlSubmit{ repo_url, user_id } => {
                            self.modal = None;
                            Task::done(PVCSGUIMessage::Server(ServerMessage::Add { repo_url, user_id }))
                        },
                        serverconnections::Event::AddServerUrlBack => {
                            self.modal = None;
                            Task::none()
                        },
                    },
                    None => Task::none(),
                }
            },
            Message::CreateWorkspaceModal(msg) => {
                match self.create_workspace.update(msg) {
                    Some(event) => match event {
                        createworkspace::Event::CreateWorkspace{ repo_url, user_id, name, dir } =>{
                            let dir  = RelativePathBuf::from_path(dir).unwrap();
                            Task::done(PVCSGUIMessage::CreateWorkspace(CreateWorkspaceMessage::CreateWorkspace { repo_url, user_id, name, dir }))
                        },
                        createworkspace::Event::Back => {
                            self.modal = None;
                            Task::none()
                        },
                    },
                    None => Task::none(),
                }    
            },
        }
    }

    pub fn view(&self) -> Element<Message> {        
        let home_group = center(
            column![
                button(
                    row![
                        text("Sign Out"),
                        text(Bootstrap::DoorOpenFill.to_string()).font(iced_fonts::BOOTSTRAP_FONT),
                    ].spacing(5)
                ).on_press(Message::SignOutPressed),
                self.server_connections.view().map(Message::ServerConnectionsModal),
                button(text("Open Workspace"))
                    .on_press_maybe(self.selected.as_ref().and(Some(Message::OpenWorkspacePressed))),
                button(text("Create Workspace"))
                    .on_press_maybe(self.selected.as_ref().and(Some(Message::CreateWorkspacePressed))),
            ]
        );
        
        let underlay = stack![
            center(home_group).padding(20),
        ];
    
        let overlay = match &self.modal {
            Some(modal) => match modal {
                HomeModal::CreateWorkspace => Some(self.create_workspace.view_modal_overlay().map(Message::CreateWorkspaceModal)),
                HomeModal::ServerConnections => Some(self.server_connections.view_modal_overlay().map(Message::ServerConnectionsModal)),
            },
            None => None,
        };

        stack![underlay]
            .push_maybe(overlay)
            .into()
    }
}
