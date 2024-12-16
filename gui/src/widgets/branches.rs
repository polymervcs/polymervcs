use std::path::PathBuf;

use common::open_db;
use common::db::branch::Branch;
use iced::widget::scrollable::{Anchor, Scrollbar};
use iced::widget::{button, scrollable};
use iced::{alignment::Vertical, Element, widget::{column, scrollable::{Direction, RelativeOffset}, text}, Length};

#[derive(Debug, Clone)]
pub enum Message {
    Refresh,
    Scrolled(scrollable::Viewport),
}

#[derive(Debug, Clone)]
pub enum Event {
    Refresh
}

#[derive(Debug, Clone)]
pub struct Branches {
    pub db_path: PathBuf,
    pub branches: Vec<Branch>,
    pub scrollable_id: scrollable::Id,
    pub scroll_pos: RelativeOffset,
}

impl Branches {
    pub fn update(&mut self, msg: Message) -> Option<Event> {
        match msg {
            Message::Refresh => {
                let db = open_db(&self.db_path).unwrap();
                let r = db.r_transaction().unwrap();
                self.branches = Branch::get_all(&r).unwrap();

                Some(Event::Refresh)
            },
            Message::Scrolled(viewport) => {
                self.scroll_pos = viewport.relative_offset();
                None
            },
        }
    }

    pub fn view(&self) -> Element<Message> {
        let refresh_button = button(text("Refresh").align_y(Vertical::Center))
            .on_press(Message::Refresh);
        
        let content = column(
            self.branches.iter().enumerate().map(|(_, branch)| text(branch.name.clone()).into())
        );

        let scrollable = scrollable(
            content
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