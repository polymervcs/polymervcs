use std::path::PathBuf;

use common::localconfig::localconfig;
use iced::{alignment::{Horizontal, Vertical}, widget::{button, column, container, text}, Command, Element, Length};
use iced_aw::{modal, TabLabel, Tabs};

use crate::{vcguimessage::VCGUIMessage, widgets::{createworkspace::{CreateWorkspaceState, CreateWorkspaceView}, login::LoginState, serverconnections::ServerConnectionsState}, View, VCGUI};

use super::home::{HomeModal, HomeState};

#[derive(Debug, Clone)]
pub enum WorkspaceMessage {
    SetModal(WorkspaceModal),
    OpenTab(WorkspaceTabId),
    CloseTab,
    Close,
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum WorkspaceTabId {
    Home,
    Repository,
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
}

pub fn update(vcgui: &mut VCGUI, msg: WorkspaceMessage) -> Command<VCGUIMessage> {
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
    }
}

pub fn view(state: &WorkspaceState) -> Element<'static, VCGUIMessage> {
    let home_container: Element<_> = column![
        button(
            text("Close Workspace")
            .horizontal_alignment(Horizontal::Center)
        )
        .on_press(VCGUIMessage::Workspace(WorkspaceMessage::Close)),
    ]
    .width(Length::Fill)
    .height(Length::Fill)
    .into();
    
    let underlay: Element<_> = Tabs::new(|tab_id| VCGUIMessage::Workspace(WorkspaceMessage::OpenTab(tab_id)))
        .tab_icon_position(iced_aw::tabs::Position::Bottom)
        .tab_bar_position(iced_aw::TabBarPosition::Top)
        .on_close(|_| VCGUIMessage::Workspace(WorkspaceMessage::CloseTab))
        .push(WorkspaceTabId::Home, TabLabel::Text("Home".to_owned()), home_container)
        .push(WorkspaceTabId::Repository, TabLabel::Text("Repository".to_owned()), container(text("")))
        .push(WorkspaceTabId::Branch, TabLabel::Text("Branch".to_owned()), container(text("")))
        .push(WorkspaceTabId::Settings, TabLabel::Text("Settings".to_owned()), container(text("")))
        .width(Length::Fill)
        .height(Length::Fill)
        .set_active_tab(&state.active_tab)            
        .into();

    let overlay: Option<Element<_>> = match &state.modal {
        WorkspaceModal::None => None,
    };

    modal(underlay, overlay)
        .backdrop(VCGUIMessage::Workspace(WorkspaceMessage::SetModal(WorkspaceModal::None)))
        .on_esc(VCGUIMessage::Workspace(WorkspaceMessage::SetModal(WorkspaceModal::None)))
        .align_y(Vertical::Center)
        .into()
}