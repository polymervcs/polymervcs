use std::path::PathBuf;

use common::db::branch::Branch;
use common::{DATABASE_DIR, DB_PATH, PVCS_ROOT_DIR};
use iced::widget::scrollable::{Anchor, Scrollbar};
use iced::widget::{button, scrollable};
use iced::Task;
use iced::{alignment::Vertical, Element, widget::{column, scrollable::{Direction, RelativeOffset}, text}, Length};

use crate::pvcsmessage::{DbQuery, PVCSGUIMessage};

#[derive(Debug, Clone)]
pub enum Message {
    Refresh,
    Scrolled(scrollable::Viewport),
    SetBranches(Vec<Branch>),
}

#[derive(Debug, Clone)]
pub enum Event {
    Refresh
}

#[derive(Debug, Clone)]
pub struct Branches {
    pub db_path: PathBuf,
    pub branches: Option<Vec<Branch>>,
    pub scrollable_id: scrollable::Id,
    pub scroll_pos: RelativeOffset,
}

impl Branches {
    pub fn new(last_opened_workspace: &PathBuf) -> (Self, Task<PVCSGUIMessage>) {
        let db_path = last_opened_workspace.join(PVCS_ROOT_DIR).join(DATABASE_DIR).join(DB_PATH);
        
        (
            Self {
                db_path: db_path.clone(),
                branches: None,
                scrollable_id: scrollable::Id::unique(),
                scroll_pos: RelativeOffset::START,
            },
            Task::batch(vec![
                Task::done(PVCSGUIMessage::DbQuery(DbQuery::GetBraches(db_path)))
            ])
        )
    }

    pub fn update(&mut self, msg: Message) -> Option<Event> {
        match msg {
            Message::Refresh => {
                Some(Event::Refresh)
            },
            Message::Scrolled(viewport) => {
                self.scroll_pos = viewport.relative_offset();
                None
            },
            Message::SetBranches(branches) => {
                self.branches = Some(branches);
                None
            },
        }
    }

    pub fn view(&self) -> Element<Message> {
        let refresh_button = button(text("Refresh").align_y(Vertical::Center))
            .on_press(Message::Refresh);
        
        let mut area = column![];

        if let Some(branches) = self.branches.as_ref() {
            area = area.extend(branches.iter().enumerate().map(|(_, branch)| text(branch.name.clone()).into()));
        }

        let scrollable = scrollable(
            area
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .direction(Direction::Vertical(Scrollbar::new()
            .width(10)
            .margin(0)
            .scroller_width(10)
            .anchor(Anchor::Start)
        ))
        .on_scroll(|viewport| Message::Scrolled(viewport));

        column![
            refresh_button,
            scrollable,
        ].into()    
    }
}