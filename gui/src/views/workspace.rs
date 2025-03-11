use std::path::PathBuf;

use iced::{widget::{button, column, row, stack, text}, Element, Length, Task};
use iced_aw::{TabLabel, Tabs};
use iced_fonts::Bootstrap;
use url::Url;

use crate::{pvcsmessage::{CommitMessage, DbQuery, PVCSGUIMessage, SignOutMessage, UndoMessage, WorkspaceMessage}, widgets::{branches::{self, Branches}, commits::{self, Commits}, pendingchanges::{self, PendingChanges}, servererror::{self, ServerError}}};

#[derive(Debug, Clone)]
pub enum Message {
    SignOutPressed,
    OpenTab(WorkspaceTabId),
    CloseTab,
    PendingChanges(pendingchanges::Message),
    Branches(branches::Message),
    Commits(commits::Message),
    Close,
    
    Commit(CommitMessage),
    Undo(UndoMessage),
    
    Server404Message(servererror::Message),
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
    ServerNotFound
}

#[derive(Clone)]
pub struct Workspace {
    pub workspace_dir: PathBuf,
    pub active_tab: WorkspaceTabId,
    pub modal: Option<WorkspaceModal>,

    pub pending_changes: PendingChanges,
    pub commits: Commits,
    pub branches: Branches,

    pub server404: ServerError,
}

impl Workspace {
    pub fn new<'a>(workspace_dir: &PathBuf, repo_url: &Url, active_tab: WorkspaceTabId) -> (Self, Task<PVCSGUIMessage>) {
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
                server404: ServerError::new(repo_url),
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

                match event {
                    pendingchanges::Event::Refresh => Task::done(PVCSGUIMessage::Refresh),
                    pendingchanges::Event::UpdatePendingComment(comment) => Task::done(PVCSGUIMessage::DbQuery(DbQuery::UpdatePendingComment { workspace_dir: self.workspace_dir.clone(), new_comment: comment })),
                    pendingchanges::Event::Commit{ comment, workspace_dir} => Task::done(PVCSGUIMessage::Commit(CommitMessage::Commit { comment, workspace_dir })),
                    pendingchanges::Event::PendingFileSelection{ workspace_dir, selected, path } => Task::done(PVCSGUIMessage::DbQuery(DbQuery::UpdatePendingFileSelection { workspace_dir, selected, path })),
                    pendingchanges::Event::PendingFileUndo { workspace_dir } => Task::done(PVCSGUIMessage::DbQuery(DbQuery::UndoPendingFiles { workspace_dir })),
                    pendingchanges::Event::ServerError => {
                        self.modal = Some(WorkspaceModal::ServerNotFound);
                        Task::none()
                    }
                }
            },
            Message::Branches(msg) => {
                let Some(event) = self.branches.update(msg) else {
                    return Task::none();
                };
        
                match event {
                    branches::Event::Refresh => Task::done(PVCSGUIMessage::Refresh),
                    branches::Event::ServerError => {
                        self.modal = Some(WorkspaceModal::ServerNotFound);
                        Task::none()
                    }
                }
            },
            Message::Commits(msg) => {
                let Some(event) = self.commits.update(msg) else {
                    return Task::none();                    
                };

                match event {
                    commits::Event::Refresh => Task::done(PVCSGUIMessage::Refresh),
                    commits::Event::ServerError => {
                        self.modal = Some(WorkspaceModal::ServerNotFound);
                        Task::none()
                    }
                }
            },
            Message::Close => Task::done(PVCSGUIMessage::Workspace(WorkspaceMessage::Close)),
            Message::Commit(msg) => {
                let _ = self.pending_changes.update(pendingchanges::Message::Commit(msg));
                Task::none()
            },
            Message::Undo(msg) => {
                let _ = self.pending_changes.update(pendingchanges::Message::Undo(msg));
                Task::none()
            }
            Message::SignOutPressed => Task::done(PVCSGUIMessage::Signout(SignOutMessage::SignOut)),
            Message::Server404Message(msg) => {
                let Some(evt) = self.server404.update(msg) else {
                    return Task::none();
                };

                match evt {
                    servererror::Event::Refresh => Task::done(PVCSGUIMessage::Refresh),
                    servererror::Event::CloseWorkspace => Task::done(PVCSGUIMessage::Workspace(WorkspaceMessage::Close)),
                }                
            },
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

        let overlay: Option<Element<_>> =  self.modal.as_ref().and_then(|modal| { match modal {
            WorkspaceModal::ServerNotFound => Some(self.server404.view_modal().map(Message::Server404Message)),
        }});

        stack![underlay]
            .push_maybe(overlay)
            .into()
    }
}