use iced::{widget::{container, text}, Element};

use crate::pvcsmessage::PVCSGUIMessage;

pub fn view() -> Element<'static, PVCSGUIMessage> {
    container(text("")).into()
}