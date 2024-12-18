mod ipc;
mod pvcsmessage;

mod views;
mod widgets;

use std::sync::Arc;

use common::{client::{createworkspace::{create_workspace, CreateWorkspaceArgs}, signin}, db::user::UserId, ipc::WorkspaceWatcherIPCSender, localconfig::localconfig::LocalConfig};

use iced::{font, Element, Subscription, Task};
use iced_fonts::BOOTSTRAP_FONT_BYTES;
use pvcsmessage::PVCSGUIMessage;
use views::{home::Home, signin::Signin, workspace::{self, Workspace}};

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
    config: LocalConfig,
    active_view: View,
}

impl PVCSGUI {
    fn new() -> (Self, Task<PVCSGUIMessage>) {
        let config = LocalConfig::read(&LocalConfig::path()).unwrap();
        let mut new = Self{ ipc_tx: None, config, active_view: View::Signin(Signin::new()) };
        new.init();

        (new, font::load(BOOTSTRAP_FONT_BYTES).map(PVCSGUIMessage::IconFontLoaded),)
    } 

    fn init(&mut self) {
        let config = LocalConfig::read(&LocalConfig::path()).unwrap();
        let config_active_view = config.clone();

        self.ipc_tx = None;
        self.config = config;
        self.active_view = match config_active_view.last_session {
            Some((repo_url, user_id, _)) => {
                View::Home(Home::new(repo_url, user_id, config_active_view.last_opened_workspace.clone(), config_active_view.servers.clone()))
            },
            None => View::Signin(Signin::new()),
        };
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
                    workspace::Event::Close => {
                        let config = LocalConfig::read(&LocalConfig::path()).unwrap();
                        self.active_view = match config.last_session {
                            Some((repo_url, user_id, _)) => {
                                View::Home(Home::new(repo_url, user_id, config.last_opened_workspace.clone(), config.servers.clone()))
                            },
                            None => View::Signin(Signin::new()),
                        };
                        Task::none()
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
                    Event::OpenWorkspace { dir } => {
                        Task::perform(async move {
                            let mut local_config = LocalConfig::read(&LocalConfig::path()).unwrap();
                            local_config.last_opened_workspace = Some(dir);
                            let _ = local_config.write(&LocalConfig::path());
                        }, |_| PVCSGUIMessage::LocalConfigReload)
                    },
                    Event::CreateWorkspace { repo_url, user_id, name, dir } => {
                        Task::perform(async move {
                            let mut local_config = LocalConfig::read(&LocalConfig::path()).unwrap();
                            if let Err(err) = create_workspace(&local_config, CreateWorkspaceArgs { repo_url, user_id, dir: dir.clone(), name },).await {
                                eprintln!("{:?}", err);
                                return;
                            }

                            local_config.last_opened_workspace = Some(dir);
                            let _ = local_config.write(&LocalConfig::path());
                        }, |_| PVCSGUIMessage::LocalConfigReload)
                    },
                    Event::AddServer{ repo_url, user_id } => {
                        let mut local_config = LocalConfig::read(&LocalConfig::path()).unwrap();
                        
                        let mut servers = local_config.servers.remove(&user_id).unwrap_or_default();
                        servers.insert(repo_url);
                        local_config.servers.insert(user_id, servers.clone());
                        
                        let _ = local_config.write(&LocalConfig::path());

                        home.server_connections.selected = None;
                        home.server_connections.servers = servers;

                        Task::done(PVCSGUIMessage::LocalConfigReload)
                    },
                    Event::RemoveServer { repo_url, user_id } => {
                        let mut local_config = LocalConfig::read(&LocalConfig::path()).unwrap();
                        let Some(session) = local_config.sessions.get(&user_id) else {
                            return Task::none();
                        };
                        local_config.last_session = Some((repo_url.clone(), user_id, session.clone()));
                        let _ = local_config.write(&LocalConfig::path());

                        home.server_connections.selected = Some(repo_url);

                        Task::none()
                    },
                    Event::SelectServer { repo_url, user_id } => {
                        let mut local_config = LocalConfig::read(&LocalConfig::path()).unwrap();
                        let Some(session) = local_config.sessions.get(&user_id) else {
                            return Task::none();
                        };
                        local_config.last_session = Some((repo_url.clone(), user_id, session.clone()));
                        let _ = local_config.write(&LocalConfig::path());

                        home.server_connections.selected = Some(repo_url);

                        Task::none()
                    },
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
                            match signin::signin(&email, &password).await {
                                Ok(session) => {
                                    let mut local_config = LocalConfig::read(&LocalConfig::path()).unwrap();
                                    local_config.sessions.insert(UserId::from(&session.user.id), session);                                    
                                    let _ = local_config.write(&LocalConfig::path());
                                },
                                Err(err) => {},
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
