use iced::{Alignment, Element};
use iced::widget::{column, text};

use crate::vcguimessage::VCGUIMessage;

pub fn sidebar() -> Element<'static, VCGUIMessage> {
    column![
        text("Workspace"),
        text("Pending"),
        text("Branch View"),
    ]
    .align_items(Alignment::Start)
    .padding(5)
    .spacing(10)
    .into()
}