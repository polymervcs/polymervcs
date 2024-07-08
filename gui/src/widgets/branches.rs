use iced::{widget::{container, text}, Element};

use crate::vcguimessage::VCGUIMessage;

pub fn view() -> Element<'static, VCGUIMessage> {
    container(text("")).into()
}