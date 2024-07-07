mod ipc;
mod vcguimessage;

mod views;
mod widgets;

use std::sync::Arc;

use common::{client::{login::login}, ipc::WorkspaceWatcherIPCSender, localconfig::localconfig};

use iced::{executor, font, Application, Command, Element, Settings, Subscription, Theme};
use vcguimessage::{VCGUIMessage, WorkspaceMessage};
use views::{home::{self, view, HomeModal, HomeState}, workspace::{self, WorkspaceModal, WorkspaceState}};
use widgets::{createworkspace::{self, CreateWorkspaceState, CreateWorkspaceView}, login::{self, LoginState}, serverconnections::{self, ServerConnectionsState}};

fn main() -> Result<(), iced::Error>{
    VCGUI::run(Settings::default())
}

#[derive(Debug, Clone)]
pub enum View {
    Home(HomeState),
    Workspace(WorkspaceState),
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
            Some(_) => View::Workspace(WorkspaceState {
                active_tab: workspace::WorkspaceTabId::Home,
                modal: WorkspaceModal::None,
            }),
            None => View::Home(HomeState {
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
            }),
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
            VCGUIMessage::ServerConnectionMessage(msg) => serverconnections::update(self, msg),
            VCGUIMessage::Home(msg) => home::update(self, msg),
            VCGUIMessage::CreateWorkspace(msg) => createworkspace::update(self, msg),
            VCGUIMessage::Login(msg) => login::update(self, msg),
            VCGUIMessage::Workspace(msg) => workspace::update(self, msg),
        }   
    }

    fn subscription(&self) -> Subscription<Self::Message> {
        ipc::subscription().map(VCGUIMessage::IPCEvent)
    }

    fn view(&self) -> Element<Self::Message> {
        match &self.active_view {
            View::Home(home_state) => home::view(home_state),
            View::Workspace(workspace_state) => workspace::view(workspace_state)
        }        
    }
}
