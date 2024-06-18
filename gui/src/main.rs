mod ipc;
mod vcguimessage;

mod widgets;

use std::path::PathBuf;

use iced::{executor, widget::{column, container, row, text}, Application, Command, Element, Length, Settings, Theme};
use vcguimessage::VCGUIMessage;
use widgets::{header::header, sidebar::sidebar};

fn main() -> Result<(), iced::Error>{
    VCGUI::run(Settings::default())
}

#[derive(Debug)]
struct VCGUI {
    workspace_name: String,
    workspace_path: PathBuf
}

impl Application for VCGUI {
    type Message = VCGUIMessage;
    type Theme = Theme;
    type Executor = executor::Default;
    type Flags = ();

    fn new(_: Self::Flags) -> (Self, Command<VCGUIMessage>) {
        (
            Self { 
                workspace_name: "".to_owned(),
                workspace_path: std::env::current_dir().unwrap(),
            },  
            Command::perform(get_workspace_name(), VCGUIMessage::WorkspaceName)
        )
    }

    fn title(&self) -> String { "VCGUI".to_owned() }

    fn update(&mut self, msg: Self::Message) -> Command<Self::Message> {
        match msg {
            VCGUIMessage::WorkspaceName(workspace_name) => {
                self.workspace_name = workspace_name;
                Command::none()
            },
            VCGUIMessage::WorkspaceUpdated => {
                Command::none()
            },
        }
    }

    fn subscription(&self) -> iced::Subscription<Self::Message> {        
        ipc::subscription(&self.workspace_path)        
    }

    fn view(&self) -> Element<Self::Message> {
        column![
            header(),
            row![
                sidebar(),
                container(
                    text(&self.workspace_name[..])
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

async fn get_workspace_name() -> String {

    "".to_owned()
}