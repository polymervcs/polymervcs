mod vgguimessage;

use iced::{widget::{container, text}, Element, Length, Sandbox, Settings};
use vgguimessage::VCGUIMessage;

fn main() -> Result<(), iced::Error>{
    VCGUI::run(Settings::default())
}

#[derive(Debug, Default)]
struct VCGUI {

}

impl Sandbox for VCGUI {
    type Message = VCGUIMessage;

    fn new() -> Self {
        VCGUI::default()
    }

    fn title(&self) -> String { "VCGUI".to_owned() }

    fn update(&mut self, event: Self::Message) {
        
    }

    fn view(&self) -> Element<Self::Message> {
        container(
            text("Testing"),
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .padding(20)
        .center_x()
        .center_y()
        .into()
    }    
}