use std::path::PathBuf;

use common::{localconfig::localconfig, workspace::op::refreshpending::refresh_pending};
use iced::{alignment::{Horizontal, Vertical}, widget::{button, column, text}, Command, Element, Length};
use iced_aw::{modal, TabLabel, Tabs};

use crate::{pvcsmessage::PVCSGUIMessage, widgets::{branches::{self, BranchesMessage, BranchesState}, createworkspace::{CreateWorkspaceState, CreateWorkspaceView}, login::LoginState, pendingchanges::{self, PendingChangesMessage, PendingChangesState}, serverconnections::ServerConnectionsState, settings}, View, VCGUI};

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

pub fn update(vcgui: &mut VCGUI, msg: WorkspaceMessage) -> Command<PVCSGUIMessage> {
    let View::Workspace(workspace_state) = &vcgui.active_view else {
        return Command::none();
    };
    
    match msg {
        WorkspaceMessage::SetModal(modal) => {
            let mut workspace_state = workspace_state.clone();
            workspace_state.modal = modal;
            vcgui.active_view = View::Workspace(workspace_state);
            Command::none()
        },
        WorkspaceMessage::OpenTab(tab_id) => {            
            let mut workspace_state = workspace_state.clone();
            workspace_state.active_tab = tab_id;
            vcgui.active_view = View::Workspace(workspace_state);
            Command::none()
        },
        WorkspaceMessage::CloseTab => {
            Command::none()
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
            let mut config = localconfig::read(&localconfig::path()).unwrap();
            config.last_opened_workspace = None;
            let _ = localconfig::write(&localconfig::path(), &config);

            vcgui.active_view = View::Home(HomeState {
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
            });
            Command::none()
        },
        WorkspaceMessage::Refresh => {
            Command::perform(async move {
                
            }, |_| PVCSGUIMessage::None)
        },
        WorkspaceMessage::Commit => {
            Command::none()
        },
    }
}

pub fn view(state: &WorkspaceState) -> Element<'static, PVCSGUIMessage> {
    let home_container: Element<_> = column![
        button(
            text("Close Workspace")
            .horizontal_alignment(Horizontal::Center)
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

    modal(underlay, overlay)
        .backdrop(PVCSGUIMessage::Workspace(WorkspaceMessage::SetModal(WorkspaceModal::None)))
        .on_esc(PVCSGUIMessage::Workspace(WorkspaceMessage::SetModal(WorkspaceModal::None)))
        .align_y(Vertical::Center)
        .into()
}