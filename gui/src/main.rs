mod ipc;
mod pvcsmessage;

mod views;
mod widgets;

use std::sync::Arc;

use common::{auth::user, client::{createworkspace::{create_workspace, CreateWorkspaceArgs}, openworkspace::open_workspace, signin}, db::user::UserId, ipc::WorkspaceWatcherIPCSender, localconfig::localconfig::{LocalConfig, SignInState}};

use iced::{font, Element, Subscription, Task};
use iced_fonts::BOOTSTRAP_FONT_BYTES;
use pvcsmessage::PVCSGUIMessage;
use views::{home::Home, signin::Signin, workspace::Workspace};

fn main() -> iced::Result {
    iced::application(PVCSGUI::title, PVCSGUI::update, PVCSGUI::view)
        .subscription(PVCSGUI::subscription)
        .run_with(PVCSGUI::new)
}

#[derive(Debug, Clone)]
pub enum View {
    Home(Home),
    Signin(Signin),
    Workspace(Workspace),
}

#[derive(Debug)]
struct PVCSGUI {
    ipc_tx: Option<Arc<WorkspaceWatcherIPCSender>>,
    active_view: View,
}

impl PVCSGUI {
    fn new() -> (Self, Task<PVCSGUIMessage>) {
        let mut new = Self{ ipc_tx: None, active_view: View::Signin(Signin::new()) };
        new.init();

        (new, font::load(BOOTSTRAP_FONT_BYTES).map(PVCSGUIMessage::IconFontLoaded),)
    } 

    fn init(&mut self) {
        self.ipc_tx = None;
        
        let config = LocalConfig::read(&LocalConfig::path()).unwrap();

        use common::localconfig::localconfig::SignInState;
        self.active_view = match config.singed_in_state {
            Some(signed_in) => match signed_in {
                SignInState::SignedIn(user_id, selected) => {
                    View::Home(Home::new( user_id, None, config.servers, selected))
                },
                SignInState::ActiveWorkspace(user_id, repo_url, dir) => View::Workspace(Workspace::new(&dir)),
            },
            None => View::Signin(Signin::new()) 
        }
    }

    fn title(&self) -> String { "VCGUI".to_owned() }

    fn update(&mut self, msg: PVCSGUIMessage) -> Task<PVCSGUIMessage> {
        match msg {
            PVCSGUIMessage::LocalConfigReload => {
                self.init();
                Task::none()
            },
            PVCSGUIMessage::IconFontLoaded(_) => Task::none(),
            PVCSGUIMessage::IPCEvent(evt) => {
                match evt {
                    ipc::IPCEvent::Connected(ipc_tx) => {
                        self.ipc_tx = Some(ipc_tx);
                        Task::none()
                    },
                    ipc::IPCEvent::WorkspaceUpdated => {
                        println!("Workspace updated");
                        Task::none()
                    },
                }
            },
            PVCSGUIMessage::Workspace(msg) => {
                let View::Workspace(workspace) = &mut self.active_view else {
                    return Task::none();
                };

                let Some(event) = workspace.update(msg) else {
                    return Task::none();
                };

                match event {
                    views::workspace::Event::Close => {
                        let Ok(workspace) = open_workspace(&workspace.dir) else { 
                            return Task::none();
                        };

                        let mut config = LocalConfig::read(&LocalConfig::path()).unwrap();
                        config.singed_in_state = Some(SignInState::SignedIn(workspace.user_id, Some(workspace.repository_url)));
                        let _ = config.write(&LocalConfig::path());

                        Task::done(PVCSGUIMessage::LocalConfigReload)
                    },
                }
            },
            PVCSGUIMessage::Home(msg) => {
                let View::Home(home) = &mut self.active_view else {
                    return Task::none();
                };
                
                let Some(event) = home.update(msg) else {
                    return Task::none();
                };

                use views::home::Event;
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

                        Task::done(PVCSGUIMessage::LocalConfigReload)
                    },
                    Event::OpenWorkspace { dir } => {
                        let Ok(workspace) = open_workspace(&dir) else { 
                            return Task::none();
                        };

                        let mut config = LocalConfig::read(&LocalConfig::path()).unwrap();
                        config.workspaces.insert(dir.clone());
                        config.singed_in_state = Some(SignInState::ActiveWorkspace(home.user_id, workspace.repository_url, dir));
                        let _ = config.write(&LocalConfig::path());

                        Task::done(PVCSGUIMessage::LocalConfigReload)
                    },
                    Event::CreateWorkspace { repo_url, user_id, name, dir } => {
                        Task::perform(async move {
                            let config = LocalConfig::read(&LocalConfig::path()).unwrap();
                            if let Err(err) = create_workspace(&config, CreateWorkspaceArgs { repo_url, user_id, dir: dir.clone(), name },).await {
                                eprintln!("{:?}", err);
                                return;
                            }
                            let _ = config.write(&LocalConfig::path());
                        }, |_| PVCSGUIMessage::LocalConfigReload)
                    },
                    Event::AddServer{ repo_url, user_id } => {
                        let mut local_config = LocalConfig::read(&LocalConfig::path()).unwrap();
                        
                        let mut servers = local_config.servers.remove(&user_id).unwrap_or_default();
                        servers.insert(repo_url.clone());
                        local_config.servers.insert(user_id, servers.clone());
                        local_config.singed_in_state = Some(SignInState::SignedIn(user_id, Some(repo_url)));
                        let _ = local_config.write(&LocalConfig::path());
                        Task::done(PVCSGUIMessage::LocalConfigReload)
                    },
                    Event::RemoveServer { repo_url, user_id } => {
                        let mut local_config = LocalConfig::read(&LocalConfig::path()).unwrap();
                        if let Some(servers) = local_config.servers.get_mut(&user_id) {
                            servers.remove(&repo_url);                            
                        }
                        local_config.singed_in_state = Some(SignInState::SignedIn(user_id, None));
                        let _ = local_config.write(&LocalConfig::path());
                        Task::done(PVCSGUIMessage::LocalConfigReload)
                    },
                    Event::ServerSelected { repo_url, user_id } => {
                        let mut local_config = LocalConfig::read(&LocalConfig::path()).unwrap();
                        local_config.singed_in_state = Some(SignInState::SignedIn(user_id, Some(repo_url)));
                        let _ = local_config.write(&LocalConfig::path());
                        Task::done(PVCSGUIMessage::LocalConfigReload)
                    }
                }
            },
            PVCSGUIMessage::Signin(msg) => {
                let View::Signin(signin) = &mut self.active_view else {
                    return Task::none();
                };
                
                let Some(event) = signin.update(msg) else {
                    return Task::none();
                };
                
                use views::signin::Event;
                match event {
                    Event::Signin { email, password } => {
                        Task::perform(async move {
                            let mut local_config = LocalConfig::read(&LocalConfig::path()).unwrap();
                            match signin::signin(&email, &password).await {
                                Ok(session) => {
                                    let user_id = UserId::from(&session.user.id);
                                    local_config.sessions.insert(user_id, session); 
                                    local_config.singed_in_state = Some(SignInState::SignedIn(user_id, None));
                                    let _ = local_config.write(&LocalConfig::path());
                                },
                                Err(_) => {
                                    local_config.singed_in_state = None;
                                },
                            }                            
                        }, |_| PVCSGUIMessage::LocalConfigReload)
                    },
                }
            }
        }   
    }

    fn subscription(&self) -> Subscription<PVCSGUIMessage> {
        Subscription::run(ipc::subscription).map(PVCSGUIMessage::IPCEvent)
    }

    fn view(&self) -> Element<PVCSGUIMessage> {
        match &self.active_view {
            View::Home(home) => home.view().map(PVCSGUIMessage::Home),
            View::Workspace(workspace) => workspace.view().map(PVCSGUIMessage::Workspace),
            View::Signin(signin) => signin.view().map(PVCSGUIMessage::Signin),
        }
    }
}
