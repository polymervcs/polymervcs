use std::path::PathBuf;

use common::db::commit::Commit;
use common::pvcserror::PVCSError;
use iced::widget::scrollable::{Anchor, Scrollbar};
use iced::widget::{button, scrollable};
use iced::Task;
use iced::{alignment::Vertical, Element, widget::{column, scrollable::{Direction, RelativeOffset}, text}, Length};

use crate::pvcsmessage::{DbQuery, GetCommitsResult, PVCSGUIMessage};



#[derive(Debug, Clone)]
pub enum Message {
    Refresh,
    Scrolled(scrollable::Viewport),
    GetCommitsResult(GetCommitsResult),
}

#[derive(Debug, Clone)]
pub enum Event {
    Refresh,
    ServerError,
}

#[derive(Debug, Clone)]
pub struct Commits {
    pub commits: Option<Vec<Commit>>,
    pub scrollable_id: scrollable::Id,
    pub scroll_pos: RelativeOffset,
}

impl Commits {
    pub fn new(workspace_dir: &PathBuf) -> (Self, Task<PVCSGUIMessage>) {
        (
            Self {
                commits: None,
                scrollable_id: scrollable::Id::unique(),
                scroll_pos: RelativeOffset::START,
            },
            Task::batch(vec![
                Task::done(PVCSGUIMessage::DbQuery(DbQuery::GetCommits{ workspace_dir: workspace_dir.clone() } ))
            ])
        )
    }

    pub fn update(&mut self, msg: Message) -> Option<Event> {
        match msg {
            Message::Refresh =>Some(Event::Refresh),
            Message::Scrolled(viewport) => {
                self.scroll_pos = viewport.relative_offset();
                None
            },
            Message::GetCommitsResult(msg) => match msg {
                GetCommitsResult::InProgress => {
                    self.commits = None;
                    None
                },
                GetCommitsResult::GetCommits(commits) => {
                    self.commits = Some(commits);
                    None
                },
                GetCommitsResult::Error(error) => match *error {
                    PVCSError::ReqwestError(_) => Some(Event::ServerError),
                    _ => None,
                },
            },
        }
    }

    pub fn view(&self) -> Element<Message> {
        let refresh_button = button(text("Refresh").align_y(Vertical::Center))
            .on_press(Message::Refresh);
        
        let mut area = column![];

        if let Some(commits) = self.commits.as_ref() {
            area = area.extend(commits.iter().enumerate().map(|(_, commit)| text(commit.commit_id.0.to_string()).into()));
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