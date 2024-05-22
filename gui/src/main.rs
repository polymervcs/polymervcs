mod vcguimessage;
mod widgets;

use iced::{alignment::{Horizontal, Vertical}, executor, widget::{column, container, row, text}, Application, Command, Element, Length, Sandbox, Settings, Theme};
use vcguimessage::VCGUIMessage;
use widgets::{header::header, sidebar::sidebar};

fn main() -> Result<(), iced::Error>{
    VCGUI::run(Settings {
        antialiasing: true,
        ..Default::default()
    })
}

#[derive(Debug, Default)]
struct VCGUI {

}

impl Application for VCGUI {
    type Message = VCGUIMessage;
    type Theme = Theme;
    type Executor = executor::Default;
    type Flags = ();

    fn new(_flags: ()) -> (Self, Command<VCGUIMessage>)  {
        (Self { }, Command::none())
    }

    fn title(&self) -> String { "VCGUI".to_owned() }

    fn update(&mut self, event: Self::Message) -> Command<Self::Message> {
        Command::none()
    }

    fn view(&self) -> Element<Self::Message> {
        column![
            header(),
            row![
                sidebar(),
                container(
                    text("Testing")
                )
                .width(Length::Fill)
                .height(Length::Fill)    
                .center_x()
                .center_y()
            ]
            .width(Length::Fill)
            .height(Length::Fill)     
        ]            
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    }   
}