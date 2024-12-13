use std::{path::PathBuf, str::FromStr};

use common::{db::user::UserId, localconfig::localconfig::LocalConfig};
use iced::{alignment::Horizontal, widget::{button, column, stack, text}, Element, Length, Task};
use iced_aw::{TabLabel, Tabs};
use url::Url;

use crate::{pvcsmessage::PVCSGUIMessage, widgets::{branches::{self, BranchesMessage, BranchesState}, createworkspace::{CreateWorkspaceState, CreateWorkspaceView}, signin::SigninState, pendingchanges::{self, PendingChangesMessage, PendingChangesState}, sessions::ServerConnectionsState, settings}, View, PVCSGUI};

use super::home::{HomeModal, HomeState};

#[derive(Debug, Clone)]
pub enum WorkspaceMessage {
    SetModal(WorkspaceModal),
    OpenTab(WorkspaceTabId),
    CloseTab,
    PendingChanges(PendingChangesMessage),
    Branches(BranchesMessage),
    Refresh,
    Commit,
    Close,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum WorkspaceTabId {
    Home,
    PendingChanges,
    Branch,
    Settings,
}

#[derive(Debug, Clone)]
pub enum WorkspaceModal {
    None,
}

#[derive(Debug, Clone)]
pub struct WorkspaceState {
    pub dir: PathBuf,
    pub active_tab: WorkspaceTabId,
    pub modal: WorkspaceModal,

    pub pending_changes_state: PendingChangesState,
    pub branches_state: BranchesState,
}

pub fn update(vcgui: &mut PVCSGUI, msg: WorkspaceMessage) -> Task<PVCSGUIMessage> {
    let View::Workspace(workspace_state) = &vcgui.active_view else {
        return Task::none();
    };
    
    match msg {
        WorkspaceMessage::SetModal(modal) => {
            let mut workspace_state = workspace_state.clone();
            workspace_state.modal = modal;
            vcgui.active_view = View::Workspace(workspace_state);
            Task::none()
        },
        WorkspaceMessage::OpenTab(tab_id) => {            
            let mut workspace_state = workspace_state.clone();
            workspace_state.active_tab = tab_id;
            vcgui.active_view = View::Workspace(workspace_state);
            Task::none()
        },
        WorkspaceMessage::CloseTab => {
            Task::none()
        },
        WorkspaceMessage::PendingChanges(msg) => {
            let (pending_changes_state, command) = pendingchanges::update(&workspace_state.pending_changes_state, msg);
            
            let mut workspace_state = workspace_state.clone();
            workspace_state.pending_changes_state = pending_changes_state;
            vcgui.active_view = View::Workspace(workspace_state);
            
            command
        },
        WorkspaceMessage::Branches(msg) => {
            let (braches_state, command) = branches::update(&workspace_state.branches_state, msg);
            
            let mut workspace_state = workspace_state.clone();
            workspace_state.branches_state = braches_state;
            vcgui.active_view = View::Workspace(workspace_state);

            command
        },
        WorkspaceMessage::Close => {
            let mut config = LocalConfig::read(&LocalConfig::path()).unwrap();
            config.last_opened_workspace = None;
            let _ = config.write(&LocalConfig::path());

            vcgui.active_view = View::Home(HomeState {
                modal: HomeModal::None,
                create_workspace_state: CreateWorkspaceState {
                    repo_url: None,
                    user_id: UserId::default(),
                    dir: None,
                    name: None,
                    view: CreateWorkspaceView::Idle,
                },
                signin_state: SigninState {
                    server_url: None,
                    email: None,
                    password: None,
                },
                server_connections_state: ServerConnectionsState {
                    user_id: UserId::default(),
                    selections: vec![],
                    selected: None,
                }
            });
            Task::none()
        },
        WorkspaceMessage::Refresh => {
            Task::perform(async move {
                
            }, |_| PVCSGUIMessage::None)
        },
        WorkspaceMessage::Commit => {
            Task::none()
        },
    }
}

pub fn view(state: &WorkspaceState) -> Element<PVCSGUIMessage> {
    let home_container: Element<_> = column![
        button(
            text("Close Workspace").align_x(Horizontal::Center)
        )
        .on_press(PVCSGUIMessage::Workspace(WorkspaceMessage::Close)),
    ]
    .width(Length::Fill)
    .height(Length::Fill)
    .into();

    let underlay: Element<_> = Tabs::new(|tab_id| PVCSGUIMessage::Workspace(WorkspaceMessage::OpenTab(tab_id)))
        .tab_icon_position(iced_aw::tabs::Position::Bottom)
        .tab_bar_position(iced_aw::TabBarPosition::Top)
        .on_close(|_| PVCSGUIMessage::Workspace(WorkspaceMessage::CloseTab))
        .push(WorkspaceTabId::Home, TabLabel::Text("Home".to_owned()), home_container)
        .push(WorkspaceTabId::PendingChanges, TabLabel::Text("Pending Changes".to_owned()), pendingchanges::view(&state.pending_changes_state))
        .push(WorkspaceTabId::Branch, TabLabel::Text("Branches".to_owned()), branches::view(&state.branches_state))
        .push(WorkspaceTabId::Settings, TabLabel::Text("Settings".to_owned()), settings::view())
        .width(Length::Fill)
        .height(Length::Fill)
        .set_active_tab(&state.active_tab)
        .into();

    let overlay: Option<Element<_>> = match &state.modal {
        WorkspaceModal::None => None,
    };

    let stack = stack![underlay];
    let stack = stack.push_maybe(overlay);

    stack.into()
}