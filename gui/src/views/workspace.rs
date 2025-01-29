use std::path::PathBuf;

use common::db::branch::Branch;
use iced::{widget::{button, column, stack, text}, Element, Length, Task};
use iced_aw::{TabLabel, Tabs};

use crate::{pvcsmessage::{PVCSGUIMessage, WorkspaceRefreshMessage}, widgets::{branches::{self, Branches}, pendingchanges::{self, PendingChanges}}};

#[derive(Debug, Clone)]
pub enum Message {
    SetModal(Option<WorkspaceModal>),
    OpenTab(WorkspaceTabId),
    CloseTab,
    PendingChanges(pendingchanges::Message),
    Branches(branches::Message),
    WorkspaceRefresh(WorkspaceRefreshMessage),
    SetBranches(Vec<Branch>),
    Close,
}

#[derive(Debug, Clone)]
pub enum Event {
    Refresh,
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
}

#[derive(Debug, Clone)]
pub struct Workspace {
    pub dir: PathBuf,
    pub active_tab: WorkspaceTabId,
    pub modal: Option<WorkspaceModal>,

    pub pending_changes: PendingChanges,
    pub branches: Branches,
}

impl Workspace {
    pub fn new(last_opened_workspace: &PathBuf) -> (Self, Task<PVCSGUIMessage>) {
        let (branches, branches_tasks) = Branches::new(last_opened_workspace);
        
        (
            Self {
                dir: last_opened_workspace.clone(),
                active_tab: WorkspaceTabId::PendingChanges,
                modal: None,
                pending_changes: PendingChanges {
                    comment: "".to_owned(),
                },
                branches, 
            },
            Task::batch(vec![
                branches_tasks
            ])
        )
    }

    pub fn update(&mut self, msg: Message) -> Option<Event> {        
        match msg {
            Message::SetModal(modal) => {
                self.modal = modal;
                None
            },
            Message::OpenTab(tab_id) => {            
                self.active_tab = tab_id;
                None
            },
            Message::CloseTab => {
                None
            },
            Message::PendingChanges(msg) => {
                let Some(event) = self.pending_changes.update(msg) else {
                    return None
                };

                match event {
                    pendingchanges::Event::Refresh => return Some(Event::Refresh),
                    pendingchanges::Event::Commit => None,
                }
            },
            Message::Branches(msg) => {
                let Some(event) = self.branches.update(msg) else {
                    return None;
                };
                
                match event {
                    branches::Event::Refresh => todo!(),
                }
            },
            Message::Close => Some(Event::Close),
            Message::WorkspaceRefresh(_msg) => {
                // TODO: Update workspace DB                
                None
            },
            Message::SetBranches(branches) => {
                let _ = self.branches.update(branches::Message::SetBranches(branches));
                None
            },
        }
    }

    pub fn view(&self) -> Element<Message> {
        let home_container: Element<_> = column![
            button(text("Close Workspace")).on_press(Message::Close),
        ]
        .width(Length::Fill)
        .height(Length::Fill)
        .into();

        let underlay: Element<_> = Tabs::new(|tab_id| Message::OpenTab(tab_id))
            .tab_icon_position(iced_aw::tabs::Position::Bottom)
            .tab_bar_position(iced_aw::TabBarPosition::Top)
            .on_close(|_| Message::CloseTab)
            .push(WorkspaceTabId::Home, TabLabel::Text("Home".to_owned()), home_container)
            .push(WorkspaceTabId::PendingChanges, TabLabel::Text("Pending Changes".to_owned()), self.pending_changes.view().map(Message::PendingChanges))
            .push(WorkspaceTabId::Branch, TabLabel::Text("Branches".to_owned()), self.branches.view().map(Message::Branches))
            .width(Length::Fill)
            .height(Length::Fill)
            .set_active_tab(&self.active_tab)
            .into();

        // let overlay: Option<Element<_>> = match &self.modal {
        //     WorkspaceModal::None => None,
        // };

        stack![underlay]
            //.push_maybe(overlay)
            .into()
    }
}