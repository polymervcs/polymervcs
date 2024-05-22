use iced::Element;
use iced::widget::{horizontal_space, row, text};

use crate::vcguimessage::VCGUIMessage;

pub fn header() -> Element<'static, VCGUIMessage> {
    row![
        text("_HOME_"),
        text("_REPOSITORY_"),
        text("_BRANCH_"),
        horizontal_space(),
        text("_SETTINGS_")
    ]
    .spacing(10)
    .padding(5)
    .into()
}