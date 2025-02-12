use std::{collections::{HashMap, HashSet}, path::PathBuf};

use common::{client::createworkspace::create_workspace, db::user::UserId, get_workspace, localconfig::localconfig::{LocalConfig, SignInState}, open_workspace_db};
use iced::{alignment::{Horizontal, Vertical}, futures::SinkExt, stream::try_channel, widget::{button, center, column, container, row, stack, text}, Element, Task};
use iced_fonts::Bootstrap;
use url::Url;

use crate::{pvcsmessage::{CreateWorkspaceMessage, PVCSGUIMessage}, widgets::{createworkspace::{self, CreateWorkspace}, serverconnections::{self, ServerConnections}}};

#[derive(Debug, Clone)]
pub enum Message {
    SignOutButtonPressed,
    OpenWorkspacePressed,
    CreateWorkspacePressed,
    
    CreateWorkspace(CreateWorkspaceMessage),
    CreateWorkspaceModal(createworkspace::Message),
    
    ServerConnectionsModal(serverconnections::Message),
}


#[derive(Debug, Clone)]
pub enum Event {
    SignOut,
    CreateWorkspace { repo_url: Url, user_id: UserId, name: String, dir: PathBuf },
    OpenWorkspace { dir: PathBuf, },

    AddServer{ repo_url: Url, user_id: UserId,},
    RemoveServer{ repo_url: Url, user_id: UserId },
    ServerSelected{ repo_url: Url, user_id: UserId },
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
    pub fn new(user_id: UserId, _last_workspace: Option<PathBuf>, servers: HashMap<UserId, HashSet<Url>>, selected: Option<Url>,) -> Self {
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

    pub fn update(&mut self, msg: Message) -> Option<Event> {    
        match msg {
            Message::SignOutButtonPressed => Some(Event::SignOut),
            Message::OpenWorkspacePressed => {
                rfd::FileDialog::new()
                    .set_directory("~")
                    .set_title("Open a Workspace")
                    .pick_folder()
                    .and_then(|dir| Some(Event::OpenWorkspace{ dir }))
            },
            Message::CreateWorkspace(msg) => {
                let _ = self.create_workspace.update(createworkspace::Message::CreateWorkspace(msg));
                None
            },
            Message::CreateWorkspacePressed => {
                self.modal = Some(HomeModal::CreateWorkspace);
                None
            },
            Message::ServerConnectionsModal(msg) => {
                match self.server_connections.update(msg) {
                    Some(event) => match event {
                        serverconnections::Event::Selected{ repo_url }=> {
                            self.selected = Some(repo_url.clone());
                            self.server_connections = ServerConnections::new(self.user_id, self.servers.clone(), self.selected.clone());
                            Some(Event::AddServer { repo_url, user_id: self.user_id.clone() })
                        },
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
            Message::CreateWorkspaceModal(msg) => {
                match self.create_workspace.update(msg) {
                    Some(event) => match event {
                        createworkspace::Event::Create{ repo_url, user_id, name, dir } => Some(Event::CreateWorkspace{ repo_url, user_id, name, dir }),
                        createworkspace::Event::Back => {
                            self.modal = None;
                            None
                        },
                    },
                    None => None,
                }    
            },
        }
    }
    
    pub fn task(&self, event: Option<Event>) -> Task<PVCSGUIMessage> {
        let Some(event) = event else {
            return Task::none();
        };
        
        match event {
            Event::SignOut => {
                let mut config = LocalConfig::read(&LocalConfig::path()).unwrap();
                if let Some(signed_in_state) = config.singed_in_state {
                    let user_id = match signed_in_state {
                        SignInState::SignedIn(user_id, _) => user_id,
                        SignInState::ActiveWorkspace(user_id, _, _) => user_id,
                    };      
                    
                    config.servers.remove(&user_id);
                    config.sessions.remove(&user_id);
                }
                
                config.singed_in_state = None;
                let _ = config.write(&LocalConfig::path());

                Task::none()
            },
            Event::OpenWorkspace { dir } => {
                let Ok(workspace_db) = open_workspace_db(&dir) else { 
                    return Task::none();
                };
                let workspace = get_workspace(&workspace_db).unwrap();

                let mut config = LocalConfig::read(&LocalConfig::path()).unwrap();
                let Some(user_id) = config.get_active_user_id() else {
                    return Task::none();
                };
                
                config.workspaces.insert(dir.clone());
                config.singed_in_state = Some(SignInState::ActiveWorkspace(user_id, workspace.repository_url, dir));
                let _ = config.write(&LocalConfig::path());

                Task::none()
            },
            Event::CreateWorkspace { repo_url, user_id, name, dir } => {
                let workspace_dir = dir.join(name.clone());
                Task::stream(try_channel(1, move |mut output| async move {
                    let _ = output.send(CreateWorkspaceMessage::InProgress).await;

                    let config = LocalConfig::read(&LocalConfig::path()).unwrap();
                    let token = config.get_active_session_access_token()?;
                    let _ = create_workspace(&token, &repo_url, &user_id, &name, &dir,).await;

                    let mut config = LocalConfig::read(&LocalConfig::path()).unwrap();
                    config.workspaces.insert(workspace_dir.clone());
                    config.singed_in_state = Some(SignInState::ActiveWorkspace(user_id, repo_url, workspace_dir));
                    let _ = config.write(&LocalConfig::path());
                        
                    let _ = output.send(CreateWorkspaceMessage::Result(Ok(()))).await;
                    Ok(())
                })).map(|res| match res {
                    Ok(res) => PVCSGUIMessage::CreateWorkspace(res),
                    Err(err) => PVCSGUIMessage::CreateWorkspace(CreateWorkspaceMessage::Result(Err(err))),
                })
            },
            Event::AddServer{ repo_url, user_id } => {
                let mut config = LocalConfig::read(&LocalConfig::path()).unwrap();
                
                let mut servers = config.servers.remove(&user_id).unwrap_or_default();
                servers.insert(repo_url.clone());
                config.servers.insert(user_id, servers.clone());
                config.singed_in_state = Some(SignInState::SignedIn(user_id, Some(repo_url)));
                let _ = config.write(&LocalConfig::path());
                Task::none()
            },
            Event::RemoveServer { repo_url, user_id } => {
                let mut local_config = LocalConfig::read(&LocalConfig::path()).unwrap();
                if let Some(servers) = local_config.servers.get_mut(&user_id) {
                    servers.remove(&repo_url);                            
                }
                local_config.singed_in_state = Some(SignInState::SignedIn(user_id, None));
                let _ = local_config.write(&LocalConfig::path());
                Task::none()
            },
            Event::ServerSelected { repo_url, user_id } => {
                let mut local_config = LocalConfig::read(&LocalConfig::path()).unwrap();
                local_config.singed_in_state = Some(SignInState::SignedIn(user_id, Some(repo_url)));
                let _ = local_config.write(&LocalConfig::path());
                Task::none()
            }
        }
    }

    pub fn view(&self) -> Element<Message> {
        let sign_out_button = container(
            button(
                row![
                    text("Sign Out"),
                    text(Bootstrap::DoorOpenFill.to_string()).font(iced_fonts::BOOTSTRAP_FONT),
                ].spacing(5)
            ).on_press(Message::SignOutButtonPressed),
        );
        
        let home_group = center(
            column![
                self.server_connections.view().map(Message::ServerConnectionsModal),
                button(text("Open Workspace"))
                    .on_press_maybe(self.selected.as_ref().and(Some(Message::OpenWorkspacePressed))),
                button(text("Create Workspace"))
                    .on_press_maybe(self.selected.as_ref().and(Some(Message::CreateWorkspacePressed))),
            ]
        );
        
        let underlay = stack![
            center(home_group).padding(20),
            sign_out_button.align_x(Horizontal::Left).align_y(Vertical::Top).padding(20)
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
