use common::{localconfig::localconfig::LocalConfig, DATABASE_DIR, DB_PATH, ROOT_DIR};
use iced::{alignment::Vertical, widget::{button, column, scrollable::{self, RelativeOffset}, text}, Command, Element};
use iced_aw::modal;
use native_dialog::FileDialog;

use crate::{pvcsmessage::PVCSGUIMessage, widgets::{branches::BranchesState, createworkspace::{self, CreateWorkspaceState}, signin::{self, LoginState}, pendingchanges::PendingChangesState, sessions::{self, ServerConnectionsState}}, View, VCGUI};

use super::workspace::{WorkspaceModal, WorkspaceState};

#[derive(Debug, Clone)]
pub enum HomeMessage {
    SetModal(HomeModal),
    OpenWorkspace,
}

#[derive(Debug, Clone)]
pub enum HomeModal {
    None,
    CreateNewWorkspace,
    AddServerConnection,
}

#[derive(Debug, Clone)]
pub struct HomeState { 
    pub modal: HomeModal,
    pub login_state: LoginState,
    pub server_connections_state: ServerConnectionsState,
    pub create_workspace_state: CreateWorkspaceState,
}

pub fn update(vcgui: &mut VCGUI, msg :HomeMessage) -> Command<PVCSGUIMessage> {
    let View::Home(home_state) = &vcgui.active_view else {
        return Command::none();
    };

    match msg {
        HomeMessage::SetModal(modal) => {
            let mut home_state = home_state.clone();
            home_state.modal = modal;
            vcgui.active_view = View::Home(home_state);
        },
        HomeMessage::OpenWorkspace => {
            let dir = FileDialog::new()
                .set_location("~")
                .show_open_single_dir()
                .unwrap();

            let Some(dir) = dir else {
                return Command::none();
            };
            
            let mut config = LocalConfig::read(&LocalConfig::path()).unwrap();
            config.last_opened_workspace = Some(dir.clone());
            let _ =config.write(&LocalConfig::path());

            vcgui.active_view = View::Workspace(WorkspaceState {
                dir: dir.clone(),
                active_tab: super::workspace::WorkspaceTabId::PendingChanges,
                modal: WorkspaceModal::None,
                pending_changes_state: PendingChangesState {
                    comment: "".to_owned(),
                },
                branches_state: BranchesState {
                    db_path: dir.join(ROOT_DIR).join(DATABASE_DIR).join(DB_PATH),
                    branches: vec![],
                    scrollable_id: scrollable::Id::unique(),
                    scroll_pos: RelativeOffset::START,
                },
            });
        },
    }

    Command::none()
}

pub fn view(state: &HomeState) -> Element<'static, PVCSGUIMessage> {
    let open_workspace_button = button(text("Open Workspace")
        .vertical_alignment(Vertical::Center),
    ).on_press(PVCSGUIMessage::Home(HomeMessage::OpenWorkspace));

    let mut create_workspace_button = button(text("Create Workspace").vertical_alignment(Vertical::Center));
    if state.server_connections_state.selected.is_some() {
        create_workspace_button = create_workspace_button.on_press(PVCSGUIMessage::Home(HomeMessage::SetModal(HomeModal::CreateNewWorkspace)));
    }

    let underlay: Element<_> = column![
        sessions::view(&state.server_connections_state),
        open_workspace_button,
        create_workspace_button,
    ]
    .padding(10)
    .into();

    let overlay = match &state.modal {
        HomeModal::None => None,
        HomeModal::AddServerConnection => Some(signin::view(&state.login_state)),         
        HomeModal::CreateNewWorkspace =>{
            Some(createworkspace::view(&state.create_workspace_state))
        }, 
    };

    modal(underlay, overlay)
        .backdrop(PVCSGUIMessage::Home(HomeMessage::SetModal(HomeModal::None)))
        .on_esc(PVCSGUIMessage::Home(HomeMessage::SetModal(HomeModal::None)))
        .align_y(Vertical::Center)
        .into()
}
