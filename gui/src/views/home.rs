use common::{localconfig::localconfig::LocalConfig, DATABASE_DIR, DB_PATH, ROOT_DIR};
use iced::{alignment::Vertical, widget::{button, column, scrollable::{self, RelativeOffset}, stack, text}, Element, Length, Task};
use native_dialog::FileDialog;

use crate::{pvcsmessage::PVCSGUIMessage, widgets::{branches::BranchesState, createworkspace::{self, CreateWorkspaceState}, signin::{self, SigninState}, pendingchanges::PendingChangesState, sessions::{self, ServerConnectionsState}}, View, PVCSGUI};

use super::workspace::{WorkspaceModal, WorkspaceState};

#[derive(Debug, Clone)]
pub enum HomeMessage {
    SetModal(HomeModal),
    OpenWorkspace,
}

#[derive(Debug, Clone, Default)]
pub enum HomeModal {
    #[default]
    None,
    CreateNewWorkspace,
    AddServerConnection,
}

#[derive(Debug, Clone, Default)]
pub struct HomeState { 
    pub modal: HomeModal,
    pub signin_state: SigninState,
    pub server_connections_state: ServerConnectionsState,
    pub create_workspace_state: CreateWorkspaceState,
}

pub fn update(vcgui: &mut PVCSGUI, msg :HomeMessage) -> Task<PVCSGUIMessage> {
    let View::Home(home_state) = &vcgui.active_view else {
        return Task::none();
    };

    if home_state.server_connections_state.selections.len() <= 0 {
        return Task::done(PVCSGUIMessage::Home(HomeMessage::SetModal(HomeModal::AddServerConnection)))
    }    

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
                return Task::none();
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

    Task::none()
}

pub fn view(state: &HomeState) -> Element<PVCSGUIMessage> {
    let open_workspace_button = button(text("Open Workspace").align_y(Vertical::Center),)
        .on_press(PVCSGUIMessage::Home(HomeMessage::OpenWorkspace));

    let create_workspace_button = button(text("Create Workspace")
        .align_y(Vertical::Center))
        .on_press_maybe(state.server_connections_state.selected.as_ref().map(|_| PVCSGUIMessage::Home(HomeMessage::SetModal(HomeModal::CreateNewWorkspace))));

    let underlay: Element<_> = column![
        sessions::view(&state.server_connections_state),
        open_workspace_button,
        create_workspace_button,
    ]
    .height(Length::Fill)
    .width(Length::Fill)
    .padding(10)
    .into();

    let overlay: Option<Element<_>> = match &state.modal {
        HomeModal::None => None,
        HomeModal::AddServerConnection => Some(signin::view(&state.signin_state)),         
        HomeModal::CreateNewWorkspace => Some(createworkspace::view(&state.create_workspace_state)),
    };

    stack![underlay]
        .push_maybe(overlay)
        .height(Length::Fill)
        .width(Length::Fill)
        .into()
}
