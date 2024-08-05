use std::path::PathBuf;
use std::usize;

use common::open_db;
use common::db::branch::Branch;
use iced::alignment::Vertical;
use iced::widget::{button, keyed_column, scrollable};
use iced::Element;
use iced::{widget::{column, scrollable::{Direction, Properties, RelativeOffset}, text}, Command, Length};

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

pub fn update(branches_state: &BranchesState, msg: BranchesMessage) -> (BranchesState, Command<PVCSGUIMessage>) {
    let mut branches_state = branches_state.clone();
    match msg {
        BranchesMessage::Refresh => {
            let db = open_db(&branches_state.db_path).unwrap();
            let r = db.r_transaction().unwrap();
            branches_state.branches = Branch::get_all(&r).unwrap();

            (branches_state, Command::none())
        },
        BranchesMessage::Scrolled(viewport) => {
            branches_state.scroll_pos = viewport.relative_offset();
            (branches_state, Command::none())
        },
    }
}

pub fn view(state: &BranchesState) -> Element<'static, PVCSGUIMessage> {
    let refresh_button = button(text("Refresh").vertical_alignment(Vertical::Center))
        .on_press(PVCSGUIMessage::Workspace(WorkspaceMessage::Branches(BranchesMessage::Refresh)));
    
    let content = column(
        state.branches.iter().enumerate().map(branch_view)
    );

    let scrollable = scrollable(
        content
    )
    .width(Length::Fill)
    .height(Length::Fill)
    .direction(Direction::Vertical(Properties::new()
        .width(10)
        .margin(0)
        .scroller_width(10)
        .alignment(scrollable::Alignment::Start)
    ))
    .on_scroll(|viewport| PVCSGUIMessage::Workspace(WorkspaceMessage::Branches(BranchesMessage::Scrolled(viewport))));

    column![
        refresh_button,
        scrollable,
    ].into()    
}

fn branch_view((i, branch): (usize, &Branch)) -> Element<'static, PVCSGUIMessage> {
    text(&branch.name).into()
}