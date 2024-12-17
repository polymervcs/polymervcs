mod ipc;
mod pvcsmessage;

mod views;
mod widgets;

use std::{collections::HashSet, sync::Arc};

use common::{auth::user, client::createworkspace::{create_workspace, CreateWorkspaceArgs}, ipc::WorkspaceWatcherIPCSender, localconfig::localconfig::LocalConfig, DATABASE_DIR, DB_PATH, ROOT_DIR};

use iced::{font, widget::scrollable::{self, RelativeOffset}, Element, Subscription, Task};
use iced_fonts::BOOTSTRAP_FONT_BYTES;
use pvcsmessage::PVCSGUIMessage;
use url::Url;
use views::{home::{Home, HomeModal}, workspace::{self, Workspace, WorkspaceModal}};
use widgets::{branches::Branches, createworkspace::CreateWorkspace, pendingchanges::PendingChanges, serverconnections::ServerConnections, signin::Signin};

fn main() -> iced::Result {
    iced::application(PVCSGUI::title, PVCSGUI::update, PVCSGUI::view)
        .subscription(PVCSGUI::subscription)
        .run_with(PVCSGUI::new)
}

#[derive(Debug, Clone)]
pub enum View {
    Home(Home),
    Workspace(Workspace),
}

#[derive(Debug)]
struct PVCSGUI {
    ipc_tx: Option<Arc<WorkspaceWatcherIPCSender>>,

    active_view: View,
}

impl PVCSGUI {
    fn new() -> (Self, Task<PVCSGUIMessage>) {
        let config = LocalConfig::read(&LocalConfig::path()).unwrap();
        
        let active_view = match config.last_opened_workspace {
            Some(last_opened_workspace) => View::Workspace(Workspace {
                dir: last_opened_workspace.clone(),
                active_tab: workspace::WorkspaceTabId::PendingChanges,
                modal: WorkspaceModal::None,
                pending_changes: PendingChanges {
                    comment: "".to_owned(),
                },
                branches: Branches {
                    db_path: last_opened_workspace.join(ROOT_DIR).join(DATABASE_DIR).join(DB_PATH),
                    branches: vec![],
                    scrollable_id: scrollable::Id::unique(),
                    scroll_pos: RelativeOffset::START,
                }
            }),
            None => View::Home(Home{
                modal: None,
                signin_state: Signin::default(),
                server_connections: ServerConnections::default(),
                create_workspace: CreateWorkspace::default(),
            }),
        };        
        
        (
            Self { 
                ipc_tx: None,
                active_view,
            },  
            font::load(BOOTSTRAP_FONT_BYTES).map(PVCSGUIMessage::IconFontLoaded),
        )
    }

    fn title(&self) -> String { "VCGUI".to_owned() }

    fn update(&mut self, msg: PVCSGUIMessage) -> Task<PVCSGUIMessage> {
        match msg {
            PVCSGUIMessage::None => Task::none(),
            PVCSGUIMessage::LocalConfigReload => {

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
                        self.active_view = View::Home(Home::default());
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
                        }, |_| PVCSGUIMessage::None)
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
                        }, |_| PVCSGUIMessage::None)
                    },
                    Event::AddServer{ repo_url, user_id } => {
                        let mut local_config = LocalConfig::read(&LocalConfig::path()).unwrap();
                        
                        let mut servers = local_config.servers.remove(&user_id).unwrap_or_default();
                        servers.insert(repo_url);
                        local_config.servers.insert(user_id, servers.clone());
                        
                        let _ = local_config.write(&LocalConfig::path());

                        home.server_connections.selected = None;
                        home.server_connections.selections = servers.into_iter().collect::<Vec<_>>();

                        Task::none()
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
        }   
    }

    fn subscription(&self) -> Subscription<PVCSGUIMessage> {
        Subscription::run(ipc::subscription).map(PVCSGUIMessage::IPCEvent)
    }

    fn view(&self) -> Element<PVCSGUIMessage> {
        match &self.active_view {
            View::Home(home) => home.view().map(PVCSGUIMessage::Home),
            View::Workspace(workspace) => workspace.view().map(PVCSGUIMessage::Workspace),
        }
    }
}
