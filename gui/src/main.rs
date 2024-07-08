mod ipc;
mod vcguimessage;

mod views;
mod widgets;

use std::sync::Arc;

use common::{ipc::WorkspaceWatcherIPCSender, localconfig::localconfig};

use iced::{executor, font, widget::scrollable::{self, RelativeOffset}, Application, Command, Element, Settings, Subscription, Theme};
use vcguimessage::VCGUIMessage;
use views::{home::{self, HomeModal, HomeState}, workspace::{self, WorkspaceModal, WorkspaceState}};
use widgets::{branches::BranchesState, createworkspace::{self, CreateWorkspaceState, CreateWorkspaceView}, login::{self, LoginState}, pendingchanges::PendingChangesState, serverconnections::{self, ServerConnectionsState}};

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
            Some(last_opened_workspace) => View::Workspace(WorkspaceState {
                dir: last_opened_workspace,
                active_tab: workspace::WorkspaceTabId::PendingChanges,
                modal: WorkspaceModal::None,
                pending_changes_state: PendingChangesState {
                    comment: "".to_owned(),
                },
                branches_state: BranchesState {
                    scrollable_id: scrollable::Id::unique(),
                    scroll_pos: RelativeOffset::START,
                }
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
                    selections: Vec::from_iter(config.server_connections.into_iter()),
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
                    ipc::IPCEvent::WorkspaceUpdated => {
                        println!("Workspace updated");
                    },
                }
                Command::none()
            }
            VCGUIMessage::ServerConnectionMessage(msg) =>{
                let View::Home(home_state) = &self.active_view else {
                    return Command::none();
                };

                let (create_workspace_state, command) = serverconnections::update(home_state.create_workspace_state.clone(), msg);
                let mut home_state = home_state.clone();
                home_state.create_workspace_state = create_workspace_state;
                self.active_view = View::Home(home_state);

                command
            },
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
