use std::path::PathBuf;
use std::usize;

use common::open_db;
use common::db::branch::Branch;
use iced::widget::scrollable::{Anchor, Scrollbar};
use iced::widget::{button, scrollable};
use iced::{Task, Element};
use iced::{alignment::Vertical, widget::{column, scrollable::{Direction, RelativeOffset}, text}, Length};

use crate::workspace::WorkspaceMessage;
use crate::pvcsmessage::PVCSGUIMessage;

#[derive(Debug, Clone)]
pub enum BranchesMessage {
    Refresh,
    Scrolled(scrollable::Viewport),
}

#[derive(Debug, Clone)]
pub struct BranchesState {
    pub db_path: PathBuf,
    pub branches: Vec<Branch>,
    pub scrollable_id: scrollable::Id,
    pub scroll_pos: RelativeOffset,
}

pub fn update(branches_state: &BranchesState, msg: BranchesMessage) -> (BranchesState, Task<PVCSGUIMessage>) {
    let mut branches_state = branches_state.clone();
    match msg {
        BranchesMessage::Refresh => {
            let db = open_db(&branches_state.db_path).unwrap();
            let r = db.r_transaction().unwrap();
            branches_state.branches = Branch::get_all(&r).unwrap();

            (branches_state, Task::none())
        },
        BranchesMessage::Scrolled(viewport) => {
            branches_state.scroll_pos = viewport.relative_offset();
            (branches_state, Task::none())
        },
    }
}

pub fn view(state: &BranchesState) -> Element<PVCSGUIMessage> {
    let refresh_button = button(text("Refresh").align_y(Vertical::Center))
        .on_press(PVCSGUIMessage::Workspace(WorkspaceMessage::Branches(BranchesMessage::Refresh)));
    
    let content = column(
        state.branches.iter().enumerate().map(branch_view)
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
    .on_scroll(|viewport| PVCSGUIMessage::Workspace(WorkspaceMessage::Branches(BranchesMessage::Scrolled(viewport))));

    column![
        refresh_button,
        scrollable,
    ].into()    
}

fn branch_view<'a>((_i, branch): (usize, &Branch)) -> Element<PVCSGUIMessage> {
    text(branch.name.clone()).into()
}