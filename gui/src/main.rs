mod ipc;
mod pvcsmessage;

mod views;
mod widgets;

use std::sync::Arc;

use common::{db::user::UserId, ipc::WorkspaceWatcherIPCSender, localconfig::localconfig::LocalConfig, DATABASE_DIR, DB_PATH, ROOT_DIR};

use iced::{font, widget::scrollable::{self, RelativeOffset}, Element, Subscription, Task};
use iced_fonts::BOOTSTRAP_FONT_BYTES;
use pvcsmessage::PVCSGUIMessage;
use views::{home::{self, HomeModal, HomeState}, workspace::{self, WorkspaceModal, WorkspaceState}};
use widgets::{branches::BranchesState, createworkspace::{self, CreateWorkspaceState, CreateWorkspaceView}, signin::{self, SigninState}, pendingchanges::PendingChangesState, sessions::{self, ServerConnectionsState}};

fn main() -> iced::Result {
    iced::application(PVCSGUI::title, PVCSGUI::update, PVCSGUI::view)
        .subscription(PVCSGUI::subscription)
        .run_with(PVCSGUI::new)
}

#[derive(Debug, Clone)]
pub enum View {
    Home(HomeState),
    Workspace(WorkspaceState),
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
                modal: if config.sessions.len() <= 0 {
                    HomeModal::AddServerConnection
                } else {
                    HomeModal::None
                },
                create_workspace_state: CreateWorkspaceState {
                    repo_url: None,
                    user_id: UserId::default(),
                    name: None,
                    dir: None,
                    view: CreateWorkspaceView::Idle,
                },
                signin_state: SigninState {
                    email: None,
                    password: None,
                },
                server_connections_state: ServerConnectionsState {
                    selections: vec![],
                    selected: None,
                    user_id: UserId::default(),
                },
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
            }
            PVCSGUIMessage::ServerConnectionMessage(msg) =>{
                let View::Home(home_state) = &self.active_view else {
                    return Task::none();
                };

                let (create_workspace_state, command) = sessions::update(home_state.create_workspace_state.clone(), msg);
                let mut home_state = home_state.clone();
                home_state.create_workspace_state = create_workspace_state;
                self.active_view = View::Home(home_state);

                command
            },
            PVCSGUIMessage::Home(msg) => home::update(self, msg),
            PVCSGUIMessage::CreateWorkspace(msg) => createworkspace::update(self, msg),
            PVCSGUIMessage::Signin(msg) => signin::update(self, msg),
            PVCSGUIMessage::Workspace(msg) => workspace::update(self, msg),
        }   
    }

    fn subscription(&self) -> Subscription<PVCSGUIMessage> {
        Subscription::run(ipc::subscription).map(PVCSGUIMessage::IPCEvent)
    }

    fn view(&self) -> Element<PVCSGUIMessage> {
        match &self.active_view {
            View::Home(home_state) => home::view(home_state),
            View::Workspace(workspace_state) => workspace::view(workspace_state)
        }
    }
}
