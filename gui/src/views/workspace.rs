use std::path::PathBuf;

use common::{db::branch::Branch, localconfig::localconfig::{LocalConfig, SignInState}, workspace::manytomany::pendingfile::PendingFile};
use iced::{widget::{button, column, stack, text}, Element, Length, Task};
use iced_aw::{TabLabel, Tabs};

use crate::{pvcsmessage::{GetBrachesResult, GetPendingFilesResult, PVCSGUIMessage}, watcher::WorkspaceEvent, widgets::{branches::{self, Branches}, pendingchanges::{self, PendingChanges}}};

#[derive(Debug, Clone)]
pub enum Message {
    SetModal(Option<WorkspaceModal>),
    OpenTab(WorkspaceTabId),
    CloseTab,
    PendingChanges(pendingchanges::Message),
    Branches(branches::Message),
    SetPendingChanges(Vec<PendingFile>),
    SetBranches(Vec<Branch>),
    Close,
}

impl From<GetBrachesResult> for Message {
    fn from(value: GetBrachesResult) -> Message {
        match value {
            GetBrachesResult::InProgress => Message::SetBranches(vec![]),
            GetBrachesResult::GetBraches(branches) => Message::SetBranches(branches),
        }
    }
}

impl From<GetPendingFilesResult> for Message {
    fn from(value: GetPendingFilesResult) -> Self {
        match value {
            GetPendingFilesResult::InProgress => Message::SetPendingChanges(vec![]),
            GetPendingFilesResult::GetPendingFiles(pending_files) => Message::SetPendingChanges(pending_files),
        }
    }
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

#[derive(Clone)]
pub struct Workspace {
    pub active_tab: WorkspaceTabId,
    pub modal: Option<WorkspaceModal>,

    pub pending_changes: PendingChanges,
    pub branches: Branches,
}

impl Workspace {
    pub fn new<'a>(workspace_dir: &PathBuf) -> (Self, Task<PVCSGUIMessage>) {
        let (branches, branches_tasks) = Branches::new(workspace_dir);
        let (pending_changes, pending_changes_tasks) = PendingChanges::new(workspace_dir); 

        (
            Self {
                active_tab: WorkspaceTabId::PendingChanges,
                modal: None,
                pending_changes,
                branches, 
            },
            Task::batch(vec![
                branches_tasks,
                pending_changes_tasks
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
                    pendingchanges::Event::Refresh => Some(Event::Refresh),
                    pendingchanges::Event::Commit => None,
                }
            },
            Message::Branches(msg) => {
                let Some(event) = self.branches.update(msg) else {
                    return None;
                };
                
                match event {
                    branches::Event::Refresh => Some(Event::Refresh),
                }
            },
            Message::Close => Some(Event::Close),
            Message::SetBranches(branches) => {
                let _ = self.branches.update(branches::Message::SetBranches(branches));
                None
            },
            Message::SetPendingChanges(pending_changes) => {
                let _ = self.pending_changes.update(pendingchanges::Message::SetPendingChanges(pending_changes));
                None
            },
        }
    }

    pub fn task(&self, event: Option<Event>) -> Task<PVCSGUIMessage> {
        let Some(event) = event else {
            return Task::none();
        };
        
        match event {
            Event::Refresh => Task::done(PVCSGUIMessage::WorkspaceEvent(WorkspaceEvent::Refresh)), 
            Event::Close => {
                let mut config = LocalConfig::read(&LocalConfig::path()).unwrap();
                let Some(user_id) = config.get_active_user_id() else {
                    return Task::none();
                };
                config.singed_in_state = Some(SignInState::SignedIn(user_id, config.get_active_server()));
                let _ = config.write(&LocalConfig::path());

                Task::none()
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