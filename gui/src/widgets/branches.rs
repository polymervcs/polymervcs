use iced::widget::scrollable;
use iced::{widget::{column, container, scrollable::{Direction, Properties, RelativeOffset}, text}, Command, Element, Length};

use crate::workspace::WorkspaceMessage;
use crate::pvcsmessage::PVCSGUIMessage;

#[derive(Debug, Clone)]
pub enum BranchesMessage {
    Scrolled(scrollable::Viewport),
}

#[derive(Debug, Clone)]
pub struct BranchesState {
    pub scrollable_id: scrollable::Id,
    pub scroll_pos: RelativeOffset,
}

pub fn update(branches_state: &BranchesState, msg: BranchesMessage) -> (BranchesState, Command<PVCSGUIMessage>) {
    let mut branches_state = branches_state.clone();
    match msg {
        BranchesMessage::Scrolled(viewport) => {
            branches_state.scroll_pos = viewport.relative_offset();
            (branches_state, Command::none())
        },
    }
}

pub fn view(state: &BranchesState) -> Element<'static, PVCSGUIMessage> {
    let scrollable = scrollable(
        column![text("")]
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

    scrollable.into()    
}