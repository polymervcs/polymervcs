mod ipc;
mod pvcsmessage;

mod views;
mod widgets;

use std::sync::Arc;

use common::{ipc::WorkspaceWatcherIPCSender, localconfig::localconfig::LocalConfig, DATABASE_DIR, DB_PATH, ROOT_DIR};

use iced::{executor, font, widget::scrollable::{self, RelativeOffset}, Application, Command, Element, Settings, Subscription, Theme};
use pvcsmessage::PVCSGUIMessage;
use views::{home::{self, HomeModal, HomeState}, workspace::{self, WorkspaceModal, WorkspaceState}};
use widgets::{branches::BranchesState, createworkspace::{self, CreateWorkspaceState, CreateWorkspaceView}, signin::{self, LoginState}, pendingchanges::PendingChangesState, sessions::{self, ServerConnectionsState}};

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
    type Message = PVCSGUIMessage;
    type Theme = Theme;
    type Executor = executor::Default;
    type Flags = ();

    fn new(_: Self::Flags) -> (Self, Command<PVCSGUIMessage>) {
        let config = LocalConfig::read(&LocalConfig::path()).unwrap();
        
        let active_view = match config.last_opened_workspace {
            Some(last_opened_workspace) => View::Workspace(WorkspaceState {
                dir: last_opened_workspace.clone(),
                active_tab: workspace::WorkspaceTabId::PendingChanges,
                modal: WorkspaceModal::None,
                pending_changes_state: PendingChangesState {
                    comment: "".to_owned(),
                },
                branches_state: BranchesState {
                    db_path: last_opened_workspace.join(ROOT_DIR).join(DATABASE_DIR).join(DB_PATH),
                    branches: vec![],
                    scrollable_id: scrollable::Id::unique(),
                    scroll_pos: RelativeOffset::START,
                }
            }),
            None => View::Home(HomeState {
                modal: HomeModal::None,
                create_workspace_state: CreateWorkspaceState {
                    name: None,
                    dir: None,
                    session: config.last_session.clone(),
                    view: CreateWorkspaceView::Idle,
                },
                login_state: LoginState {
                    server_url: None,
                    email: None,
                    password: None,
                },
                server_connections_state: ServerConnectionsState {
                    selections: Vec::from_iter(config.sessions.into_iter().map(|session| session.0)),
                    selected: config.last_session.map(|session| session.0),
                },
            }),
        };        
        
        (
            Self { 
                ipc_tx: None,
                active_view,
            },  
            font::load(iced_aw::BOOTSTRAP_FONT_BYTES).map(PVCSGUIMessage::IconFontLoaded),
        )
    }

    fn title(&self) -> String { "VCGUI".to_owned() }

    fn update(&mut self, msg: PVCSGUIMessage) -> Command<PVCSGUIMessage> {
        match msg {
            PVCSGUIMessage::None => Command::none(),
            PVCSGUIMessage::IconFontLoaded(_) => Command::none(),
            PVCSGUIMessage::IPCEvent(evt) => {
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
            PVCSGUIMessage::ServerConnectionMessage(msg) =>{
                let View::Home(home_state) = &self.active_view else {
                    return Command::none();
                };

                let (create_workspace_state, command) = sessions::update(home_state.create_workspace_state.clone(), msg);
                let mut home_state = home_state.clone();
                home_state.create_workspace_state = create_workspace_state;
                self.active_view = View::Home(home_state);

                command
            },
            PVCSGUIMessage::Home(msg) => home::update(self, msg),
            PVCSGUIMessage::CreateWorkspace(msg) => createworkspace::update(self, msg),
            PVCSGUIMessage::Login(msg) => signin::update(self, msg),
            PVCSGUIMessage::Workspace(msg) => workspace::update(self, msg),
        }   
    }

    fn subscription(&self) -> Subscription<Self::Message> {
        ipc::subscription().map(PVCSGUIMessage::IPCEvent)
    }

    fn view(&self) -> Element<Self::Message> {
        match &self.active_view {
            View::Home(home_state) => home::view(home_state),
            View::Workspace(workspace_state) => workspace::view(workspace_state)
        }        
    }
}
