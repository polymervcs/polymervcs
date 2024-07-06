mod ipc;
mod vcguimessage;

mod views;
mod widgets;

use std::sync::Arc;

use common::{client::{createworkspace::create_workspace, login::login}, ipc::WorkspaceWatcherIPCSender, localconfig::{localconfig, serverconnection::ServerConnection}};

use iced::{executor, font, Application, Command, Element, Settings, Subscription, Theme};
use vcguimessage::VCGUIMessage;
use views::{home::Home, workspace::Workspace};
use widgets::createworkspace::CreateWorkspaceState;

fn main() -> Result<(), iced::Error>{
    VCGUI::run(Settings::default())
}

#[derive(Debug, Clone)]
pub enum View {
    Home { create_workspace_state: CreateWorkspaceState },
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
            None => View::Home{ create_workspace_state: CreateWorkspaceState::Idle},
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
            VCGUIMessage::ServerConnectionSelected(server_connection) => {
                let mut config = localconfig::read(&localconfig::path()).unwrap();
                config.last_server_connection = Some(server_connection);
                let _ = localconfig::write(&localconfig::path(), &config);
                
                Command::none()
            },
            VCGUIMessage::ServerConnectionRemoved(server_connection) => {
                //TODO
                // if let Some(server_connection) = server_connection {
                //     let mut config = localconfig::read(&localconfig::path()).unwrap();
                //     config.server_connections.remove(&server_connection);
                //     let _ = localconfig::write(&localconfig::path(), &config);
                // }
             
                Command::none()
            },
            VCGUIMessage::Login(url, email, password) => {
                Command::perform(async move {
                    if let Err(err) = login(&url, &email, &password).await {
                        eprintln!("{:?}", err);
                    }

                    let server_connection = ServerConnection{ server_url: url, email };

                    let mut config = localconfig::read(&localconfig::path()).unwrap();
                    config.server_connections.push(server_connection.clone());
                    config.last_server_connection = Some(server_connection);
                    let _ = localconfig::write(&localconfig::path(), &config);

                }, |_| VCGUIMessage::None)
            }
            VCGUIMessage::CreateWorkspace(args) => {
                Command::perform(async move {
                    if let Err(err) = create_workspace(args).await {
                        eprintln!("{:?}", err);
                    } 
                }, |_| VCGUIMessage::None)
            },
            VCGUIMessage::CreateWorkspaceStateChange(state) => {
                if let View::Home{ create_workspace_state: _ } = &self.active_view {
                    self.active_view = View::Home { create_workspace_state: state };
                }

                Command::none()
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

                self.active_view = View::Home{ create_workspace_state: CreateWorkspaceState::Idle };
                Command::none()
            },
        }   
    }

    fn subscription(&self) -> Subscription<Self::Message> {
        ipc::subscription().map(VCGUIMessage::IPCEvent)
    }

    fn view(&self) -> Element<Self::Message> {
        match &self.active_view {
            View::Home{ create_workspace_state } => {
                Home::new(
                    create_workspace_state.clone(),
                    VCGUIMessage::ServerConnectionSelected,
                    VCGUIMessage::ServerConnectionRemoved,
                    VCGUIMessage::OpenWorkspace,
                    VCGUIMessage::CreateWorkspaceStateChange,
                    VCGUIMessage::CreateWorkspace,
                    VCGUIMessage::Login
                ).into()
            },
            View::Workspace => {
                Workspace::new(|| VCGUIMessage::CloseWorkspace).into()
            },
        }        
    }
}
