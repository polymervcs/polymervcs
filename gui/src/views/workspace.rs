use std::path::PathBuf;

use common::{db::{branch::Branch, commit::Commit}, workspace::manytomany::pendingfile::PendingFile};
use iced::{widget::{button, column, row, stack, text}, Element, Length, Task};
use iced_aw::{TabLabel, Tabs};
use iced_fonts::Bootstrap;

use crate::{pvcsmessage::{CommitMessage, DbQuery, GetBrachesResult, GetCommitsResult, GetPendingFilesResult, PVCSGUIMessage, SignOutMessage, UndoMessage, WorkspaceMessage}, widgets::{branches::{self, Branches}, commits::{self, Commits}, pendingchanges::{self, PendingChanges}}};

#[derive(Debug, Clone)]
pub enum Message {
    SignOutPressed,
    SetModal(Option<WorkspaceModal>),
    OpenTab(WorkspaceTabId),
    CloseTab,
    PendingChanges(pendingchanges::Message),
    Branches(branches::Message),
    Commits(commits::Message),
    SetPendingChanges(Vec<PendingFile>),
    SetCommits(Vec<Commit>),
    SetBranches(Vec<Branch>),
    SetPendingComment(String),
    Close,
    
    Commit(CommitMessage),
    Undo(UndoMessage),
}

impl From<GetCommitsResult> for Message {
    fn from(value: GetCommitsResult) -> Message {
        match value {
            GetCommitsResult::InProgress => Message::SetCommits(vec![]),
            GetCommitsResult::GetCommits(commits) => Message::SetCommits(commits),
        }
    }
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

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum WorkspaceTabId {
    Home,
    PendingChanges,
    Branches,
    Commits,
    Settings,
}

#[derive(Debug, Clone)]
pub enum WorkspaceModal {
}

#[derive(Clone)]
pub struct Workspace {
    pub workspace_dir: PathBuf,
    pub active_tab: WorkspaceTabId,
    pub modal: Option<WorkspaceModal>,

    pub pending_changes: PendingChanges,
    pub commits: Commits,
    pub branches: Branches,
}

impl Workspace {
    pub fn new<'a>(workspace_dir: &PathBuf, active_tab: WorkspaceTabId) -> (Self, Task<PVCSGUIMessage>) {
        let (branches, branches_tasks) = Branches::new(workspace_dir);
        let (commits, commits_tasks) = Commits::new(workspace_dir);
        let (pending_changes, pending_changes_tasks) = PendingChanges::new(workspace_dir); 

        (
            Self {
                workspace_dir: workspace_dir.clone(),
                active_tab,
                modal: None,
                pending_changes,
                branches,
                commits,
            },
            Task::batch(vec![
                branches_tasks,
                commits_tasks,
                pending_changes_tasks
            ])
        )
    }

    pub fn update(&mut self, msg: Message) -> Task<PVCSGUIMessage> {        
        match msg {
            Message::SetModal(modal) => {
                self.modal = modal;
                Task::none()
            },
            Message::OpenTab(tab_id) => {            
                self.active_tab = tab_id;
                Task::none()
            },
            Message::CloseTab => {
                Task::none()
            },
            Message::PendingChanges(msg) => {
                let Some(event) = self.pending_changes.update(msg) else {
                    return Task::none()
                };

                use pendingchanges::Event;
                match event {
                    Event::Refresh => Task::done(PVCSGUIMessage::Refresh),
                    Event::UpdatePendingComment(comment) => Task::done(PVCSGUIMessage::DbQuery(DbQuery::UpdatePendingComment { workspace_dir: self.workspace_dir.clone(), new_comment: comment })),
                    Event::Commit{ comment, workspace_dir} => Task::done(PVCSGUIMessage::Commit(CommitMessage::Commit { comment, workspace_dir })),
                    Event::PendingFileSelection{ workspace_dir, selected, path } => Task::done(PVCSGUIMessage::DbQuery(DbQuery::UpdatePendingFileSelection { workspace_dir, selected, path })),
                    Event::PendingFileUndo { workspace_dir } => Task::done(PVCSGUIMessage::DbQuery(DbQuery::UndoPendingFiles { workspace_dir })),
                }
            },
            Message::Branches(msg) => {
                let Some(event) = self.branches.update(msg) else {
                    return Task::none();
                };
        
                match event {
                    branches::Event::Refresh => Task::done(PVCSGUIMessage::Refresh),
                }
            },
            Message::Commits(msg) => {
                let _ = self.commits.update(msg);
                Task::none()
            },
            Message::Close => Task::done(PVCSGUIMessage::Workspace(WorkspaceMessage::Close)),
            Message::SetCommits(commits) => {
                let _ = self.commits.update(commits::Message::SetCommits(commits));
                Task::none()
            },
            Message::SetBranches(branches) => {
                let _ = self.branches.update(branches::Message::SetBranches(branches));
                Task::none()
            },
            Message::SetPendingChanges(pending_changes) => {
                let Some(event) = self.pending_changes.update(pendingchanges::Message::SetPendingChanges(pending_changes)) else {
                    return Task::none();
                };

                match event {
                    pendingchanges::Event::Refresh => Task::done(PVCSGUIMessage::Refresh),
                    _ => Task::none(),
                }
            },
            Message::SetPendingComment(comment) => {
                let _ = self.pending_changes.update(pendingchanges::Message::SetPendingComment(comment));
                Task::none()
            }
            Message::Commit(msg) => {
                let _ = self.pending_changes.update(pendingchanges::Message::Commit(msg));
                Task::none()
            },
            Message::Undo(msg) => {
                let _ = self.pending_changes.update(pendingchanges::Message::Undo(msg));
                Task::none()
            }
            Message::SignOutPressed => Task::done(PVCSGUIMessage::Signout(SignOutMessage::SignOut)),
        }
    }

    pub fn view(&self) -> Element<Message> {
        let home_container: Element<_> = column![
            button(
                row![
                    text("Sign Out"),
                    text(Bootstrap::DoorOpenFill.to_string()).font(iced_fonts::BOOTSTRAP_FONT),
                ].spacing(5)
            ).on_press(Message::SignOutPressed),
            button(text("Close Workspace")).on_press(Message::Close),
        ]
        .width(Length::Fill)
        .height(Length::Fill)
        .into();
        
        // NOTE: MAY PANIC
        // See https://github.com/iced-rs/iced_aw/issues/322
        let underlay: Element<_> = Tabs::new(Message::OpenTab)
            .tab_icon_position(iced_aw::tabs::Position::Bottom)
            .tab_bar_position(iced_aw::TabBarPosition::Top)
            .on_close(|_| Message::CloseTab)
            .push(WorkspaceTabId::Home, TabLabel::Text("Home".to_owned()), home_container)
            .push(WorkspaceTabId::PendingChanges, TabLabel::Text("Pending Changes".to_owned()), self.pending_changes.view().map(Message::PendingChanges))
            .push(WorkspaceTabId::Commits, TabLabel::Text("Commits".to_owned()), self.commits.view().map(Message::Commits))
            .push(WorkspaceTabId::Branches, TabLabel::Text("Branches".to_owned()), self.branches.view().map(Message::Branches))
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