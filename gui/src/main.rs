mod ipc;
mod vcguimessage;

mod views;
mod widgets;

use std::sync::Arc;

use common::{client::{createworkspace::{create_workspace, CreateWorkspaceArgs}, login::login}, ipc::WorkspaceWatcherIPCSender, localconfig::{localconfig, serverconnection}};

use iced::{executor, font, widget::shader::wgpu::core::command::PassChannel, Application, Command, Element, Settings, Subscription, Theme};
use native_dialog::FileDialog;
use vcguimessage::{HomeMessage, LoginMessage, ServerConnectionMessage, VCGUIMessage};
use views::{home::{home, HomeState, HomeModal}, workspace::Workspace};
use widgets::{createworkspace::{CreateWorkspaceState, CreateWorkspaceView}, login::LoginState, serverconnections::ServerConnectionsState};

fn main() -> Result<(), iced::Error>{
    VCGUI::run(Settings::default())
}

#[derive(Debug, Clone)]
pub enum View {
    Home {
        modal: HomeModal,
        create_workspace_state: CreateWorkspaceState,
        login_state: LoginState,
        server_connections_state: ServerConnectionsState,
    },
    Workspace,
}

#[derive(Debug)]
struct VCGUI {
    ipc_tx: Option<Arc<WorkspaceWatcherIPCSender>>,

    active_view: View,
}

impl Application for VCGUI {
    type Message = VCGUIMessage;
    type Theme = Theme;
    type Executor = executor::Default;
    type Flags = ();

    fn new(_: Self::Flags) -> (Self, Command<VCGUIMessage>) {
        let config = localconfig::read(&localconfig::path()).unwrap();
        
        let active_view = match config.last_opened_workspace {
            Some(_) => View::Workspace,
            None => View::Home {
                modal: HomeModal::None,
                create_workspace_state: CreateWorkspaceState {
                    name: None,
                    dir: None,
                    server_connection: config.last_server_connection.clone(),
                    view: CreateWorkspaceView::Idle,
                },
                login_state: LoginState {
                    repository_url: None,
                    email: None,
                    password: None,
                },
                server_connections_state: ServerConnectionsState {
                    selections: config.server_connections,
                    selected: config.last_server_connection,
                },
            },
        };        
        
        (
            Self { 
                ipc_tx: None,
                active_view,
            },  
            font::load(iced_aw::BOOTSTRAP_FONT_BYTES).map(VCGUIMessage::IconFontLoaded),
        )
    }

    fn title(&self) -> String { "VCGUI".to_owned() }

    fn update(&mut self, msg: VCGUIMessage) -> Command<VCGUIMessage> {
        match msg {
            VCGUIMessage::None => Command::none(),
            VCGUIMessage::IconFontLoaded(_) => Command::none(),
            VCGUIMessage::IPCEvent(evt) => {
                match evt {
                    ipc::IPCEvent::Connected(ipc_tx) => {
                        self.ipc_tx = Some(ipc_tx);
                    },
                    ipc::IPCEvent::WorkspaceUpdated => {},
                }
                Command::none()
            }
            VCGUIMessage::ServerConnectionMessage(msg) => {
                let View::Home { modal, create_workspace_state, login_state, server_connections_state } = &self.active_view else {
                    return Command::none();
                };

                match msg {
                    ServerConnectionMessage::Selected(server_connection) => {
                        let mut config = localconfig::read(&localconfig::path()).unwrap();
                        config.last_server_connection = Some(server_connection.clone());
                        let _ = localconfig::write(&localconfig::path(), &config);

                        let mut create_workspace_state = create_workspace_state.clone();
                        create_workspace_state.server_connection = Some(server_connection);

                        self.active_view = View::Home {
                            modal: modal.clone(),
                            create_workspace_state: create_workspace_state,
                            login_state: login_state.clone(),
                            server_connections_state: server_connections_state.clone(),
                        };
                    },
                    ServerConnectionMessage::Added => todo!(),
                    ServerConnectionMessage::Removed(_) => todo!(),
                }

                Command::none()
            },
            VCGUIMessage::Home(msg) => {
                let View::Home { modal, create_workspace_state, login_state, server_connections_state } = &self.active_view else {
                    return Command::none();
                };

                match msg {
                    HomeMessage::SetModal(new_modal) => {
                        self.active_view = View::Home {
                            modal: new_modal,
                            create_workspace_state: create_workspace_state.clone(),
                            login_state: login_state.clone(),
                             server_connections_state: server_connections_state.clone(),
                        };
                    },
                    HomeMessage::OpenWorkspace => todo!(),
                }

                Command::none()
            }
            VCGUIMessage::CreateWorkspace(msg) => {
                let View::Home { modal, create_workspace_state, login_state, server_connections_state } = &self.active_view else {
                    return Command::none();
                }; 

                match msg {
                    vcguimessage::CreateWorkspaceMessage::Dir => {
                        let mut state = create_workspace_state.clone();
                        state.dir = FileDialog::new()
                            .set_location("~")
                            .show_open_single_dir()
                            .unwrap();
                        
                        self.active_view = View::Home {
                            modal: modal.clone(),
                            create_workspace_state: state,
                            login_state: login_state.clone(),
                            server_connections_state: server_connections_state.clone(),
                        };
                        Command::none()
                    },
                    vcguimessage::CreateWorkspaceMessage::Name(name) => {
                        let mut state = create_workspace_state.clone();
                        state.name = Some(name);                 
                        self.active_view = View::Home {
                            modal: modal.clone(),
                            create_workspace_state: state,
                            login_state: login_state.clone(),
                            server_connections_state: server_connections_state.clone(),
                        };
                        Command::none()
                    },
                    vcguimessage::CreateWorkspaceMessage::Path(dir) => {
                        let mut state = create_workspace_state.clone();
                        state.dir = Some(dir);                 
                        self.active_view = View::Home { 
                            modal: modal.clone(),
                            create_workspace_state: state,
                            login_state: login_state.clone(),
                            server_connections_state: server_connections_state.clone(),
                        };
                        Command::none()
                    },
                    vcguimessage::CreateWorkspaceMessage::Create => {
                        let (Some(dir), Some(name), Some(server_connection)) = (create_workspace_state.dir.clone(), create_workspace_state.name.clone(), create_workspace_state.server_connection.clone()) else {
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
            },
            VCGUIMessage::OpenWorkspace(workspace_path) => {
                let mut config = localconfig::read(&localconfig::path()).unwrap();
                config.last_opened_workspace = Some(workspace_path.clone());
                let _ = localconfig::write(&localconfig::path(), &config);

                self.active_view = View::Workspace;
                Command::none()
            },
            VCGUIMessage::CloseWorkspace => {
                let mut config = localconfig::read(&localconfig::path()).unwrap();
                config.last_opened_workspace = None;
                let _ = localconfig::write(&localconfig::path(), &config);

                self.active_view = View::Home{
                    modal: HomeModal::None,
                    create_workspace_state: CreateWorkspaceState {
                        dir: None,
                        name: None,
                        server_connection: None,
                        view: CreateWorkspaceView::Idle,
                    },
                    login_state: LoginState {
                        repository_url: None,
                        email: None,
                        password: None,
                    },
                    server_connections_state: ServerConnectionsState {
                        selections: vec![],
                        selected: None,
                    }
                };
                Command::none()
            },
            VCGUIMessage::Login(msg) => {
                match msg {
                    LoginMessage::RepositoryUrlChange(repository_url) => {
                        let View::Home { modal, create_workspace_state, login_state, server_connections_state } = &self.active_view else {
                            return Command::none();
                        };

                        self.active_view = View::Home{
                            modal: modal.clone(),
                            create_workspace_state: create_workspace_state.clone(),
                            login_state: LoginState {
                                repository_url: Some(repository_url),
                                email: login_state.email.clone(),
                                password: login_state.password.clone(),
                            },
                            server_connections_state: server_connections_state.clone(),
                        };
                        Command::none()
                    },
                    LoginMessage::EmailChange(_) => todo!(),
                    LoginMessage::PassowrdChange(_) => todo!(),
                    LoginMessage::LoginButtonPressed { repository_url, email, password } => {
                        let View::Home { modal, create_workspace_state, login_state, server_connections_state } = &self.active_view else {
                            return Command::none();
                        }; 

                        Command::perform(async move {
                            if let Err(err) = login(&repository_url, &email, &password).await {
                                eprintln!("{:?}", err);
                            }
        
                            let server_connection = serverconnection::ServerConnection{ server_url: repository_url, email };
        
                            let mut config = localconfig::read(&localconfig::path()).unwrap();
                            config.server_connections.push(server_connection.clone());
                            config.last_server_connection = Some(server_connection);
                            let _ = localconfig::write(&localconfig::path(), &config);
        
                        }, |_| VCGUIMessage::None)
                    },
                }
            },
        }   
    }

    fn subscription(&self) -> Subscription<Self::Message> {
        ipc::subscription().map(VCGUIMessage::IPCEvent)
    }

    fn view(&self) -> Element<Self::Message> {
        match &self.active_view {
            View::Home { modal, create_workspace_state, login_state, server_connections_state } => {
                home(HomeState {
                    modal: modal.clone(),
                    create_workspace_state: create_workspace_state.clone(),
                    login_state: login_state.clone(),
                    server_connections_state: server_connections_state.clone(),
                }).into()
            },
            View::Workspace => {
                Workspace::new(|| VCGUIMessage::CloseWorkspace).into()
            },
        }        
    }
}
