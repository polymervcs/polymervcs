use std::path::PathBuf;

use common::{client::openworkspace::open_workspace, localconfig::localconfig::{LocalConfig, SignInState}, DATABASE_DIR, DB_PATH, ROOT_DIR};
use iced::{alignment::Horizontal, widget::{button, column, scrollable::{self, RelativeOffset}, stack, text}, Element, Length};
use iced_aw::{TabLabel, Tabs};

use crate::widgets::{branches::{self, Branches}, pendingchanges::{self, PendingChanges}};

#[derive(Debug, Clone)]
pub enum Message {
    SetModal(Option<WorkspaceModal>),
    OpenTab(WorkspaceTabId),
    CloseTab,
    PendingChanges(pendingchanges::Message),
    Branches(branches::Message),
    Close,
}

#[derive(Debug, Clone)]
pub enum Event {
    Close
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
    pub fn new(last_opened_workspace: &PathBuf) -> Self {
        Self {
            dir: last_opened_workspace.clone(),
            active_tab: WorkspaceTabId::PendingChanges,
            modal: None,
            pending_changes: PendingChanges {
                comment: "".to_owned(),
            },
            branches: Branches {
                db_path: last_opened_workspace.join(ROOT_DIR).join(DATABASE_DIR).join(DB_PATH),
                branches: vec![],
                scrollable_id: scrollable::Id::unique(),
                scroll_pos: RelativeOffset::START,
            }
        }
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
                use pendingchanges::Event;
                let Some(event) = self.pending_changes.update(msg) else {
                    return None
                };

                match event {
                    Event::Refresh => None,
                    Event::Commit => None,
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
            Message::Close => {
                let Ok(workspace) = open_workspace(&self.dir) else {
                    return None;
                };

                let mut config = LocalConfig::read(&LocalConfig::path()).unwrap();
                config.singed_in_state = Some(SignInState::SignedIn(workspace.user_id, Some(workspace.repository_url)));
                let _ = config.write(&LocalConfig::path());

                Some(Event::Close)
            },
        }
    }

    pub fn view(&self) -> Element<Message> {
        let home_container: Element<_> = column![
            button(
                text("Close Workspace").align_x(Horizontal::Center)
            )
            .on_press(Message::Close),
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