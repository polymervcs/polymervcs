mod ipc;
mod vcguimessage;

mod widgets;

use std::{path::PathBuf, sync::Arc};

use common::{db::op::create::create, ipc::WorkspaceWatcherIPCSender};
use iced::{alignment, executor, widget::{button, column, container, row, text, text_input, Container, TextInput}, Alignment, Application, Command, Element, Length, Settings, Theme};
use native_dialog::FileDialog;
use vcguimessage::VCGUIMessage;
use widgets::{header::header, sidebar::sidebar};

fn main() -> Result<(), iced::Error>{
    VCGUI::run(Settings::default())
}

#[derive(Debug)]
struct VCGUI {
    ipc_tx: Option<Arc<WorkspaceWatcherIPCSender>>,

    new_workspace_name: Option<String>,
    new_workspace_path: Option<PathBuf>,
}

impl VCGUI {
    fn new_workspace(&self) -> Element<'static, VCGUIMessage> {
        let name_input: Element<_>  = text_input("Workspace Name", self.new_workspace_name.as_ref().unwrap_or(&"".to_owned()))
            .on_input(VCGUIMessage::NewWorkspaceNameChanged)
            .padding([0, 20])
            .into();
    
        let path_text: Element<_> = container(
                text(self.new_workspace_path.as_ref().unwrap_or(&PathBuf::new()).to_str().unwrap())
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .height(40)
        .into();
    
        let path_button = button(
            text("Choose Workspace Directory")
                .height(40)
                .vertical_alignment(alignment::Vertical::Center),
        )
        .on_press(VCGUIMessage::NewWorkspacePathChange)
        .padding([0, 20]);           
    
        let mut create_button = button(
            text("Create New Workspace")
                .height(40)
                .vertical_alignment(alignment::Vertical::Center),
        )
        .padding([0, 20]);
    
        if let (Some(name), Some(path)) = (&self.new_workspace_name, &self.new_workspace_path) {
            create_button = create_button.on_press(VCGUIMessage::CreateNewWorkspace((name.clone(), path.clone())));
        }
    
        column![
            row![path_text, path_button]
                .spacing(10)
                .padding(10)
                .align_items(Alignment::Center),
            row![name_input, create_button]
                .spacing(10)
                .padding(10)
                .align_items(Alignment::Center) 
        ]
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    }
}

impl Application for VCGUI {
    type Message = VCGUIMessage;
    type Theme = Theme;
    type Executor = executor::Default;
    type Flags = ();

    fn new(_: Self::Flags) -> (Self, Command<VCGUIMessage>) {
        (
            Self { 
                ipc_tx: None,
                new_workspace_name: None,
                new_workspace_path: None,
            },  
            Command::none()
        )
    }

    fn title(&self) -> String { "VCGUI".to_owned() }

    fn update(&mut self, msg: VCGUIMessage) -> Command<VCGUIMessage> {
        match msg {
            VCGUIMessage::IPCEvent(evt) => {
                match evt {
                    ipc::IPCEvent::Connected(ipc_tx) => {
                        self.ipc_tx = Some(ipc_tx);
                    },
                    ipc::IPCEvent::WorkspaceUpdated => {},
                }
                Command::none()
            },
            VCGUIMessage::CreateNewWorkspace((name, path)) => {
                if let Err(err) = create(&name, &path) {
                    eprintln!("{:?}", err);
                } 
                Command::none()
            },
            VCGUIMessage::NewWorkspaceNameChanged(name) => {
                self.new_workspace_name = Some(name);
                Command::none()
            },
            VCGUIMessage::NewWorkspacePathChange => {
                self.new_workspace_path = FileDialog::new()
                    .set_location("~")
                    .show_open_single_dir()
                    .unwrap();
                Command::none()
            },
        }   
    }

    fn subscription(&self) -> iced::Subscription<Self::Message> {        
        ipc::subscription().map(VCGUIMessage::IPCEvent)        
    }

    fn view(&self) -> Element<Self::Message> {
        
        
        column![
            header(),
            row![
                sidebar(),
                self.new_workspace()
            ]
            .width(Length::Fill)
            .height(Length::Fill)     
        ]            
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    }
}

