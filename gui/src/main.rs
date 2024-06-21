mod ipc;
mod vcguimessage;

mod widgets;

use std::sync::Arc;

use common::{db::op::create::create, ipc::WorkspaceWatcherIPCSender};

use iced::{alignment::{Horizontal, Vertical}, executor, font, widget::{button, column, container, row, text}, Application, Command, Element, Length, Settings, Subscription, Theme};
use iced_aw::modal;
use vcguimessage::VCGUIMessage;
use widgets::{createworkspace::CreateWorkspace, header::header, modals::Modals, sidebar::sidebar};

fn main() -> Result<(), iced::Error>{
    VCGUI::run(Settings::default())
}

#[derive(Debug)]
struct VCGUI {
    ipc_tx: Option<Arc<WorkspaceWatcherIPCSender>>,
    modal: Modals,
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
                modal: Modals::None,
            },  
            font::load(iced_aw::BOOTSTRAP_FONT_BYTES).map(VCGUIMessage::IconFontLoaded),
        )
    }

    fn title(&self) -> String { "VCGUI".to_owned() }

    fn update(&mut self, msg: VCGUIMessage) -> Command<VCGUIMessage> {
        match msg {
            VCGUIMessage::IconFontLoaded(_) => Command::none(),
            VCGUIMessage::SetModal(modal) => {
                self.modal = modal;
                Command::none()
            },
            VCGUIMessage::IPCEvent(evt) => {
                match evt {
                    ipc::IPCEvent::Connected(ipc_tx) => {
                        self.ipc_tx = Some(ipc_tx);
                    },
                    ipc::IPCEvent::WorkspaceUpdated => {},
                }
                Command::none()
            }
            VCGUIMessage::CreateWorkspace(name, path) => {
                if let Err(err) = create(&name, &path) {
                    eprintln!("{:?}", err);
                } 
                Command::perform(async {}, |()| VCGUIMessage::SetModal(Modals::None))
            },
        }   
    }

    fn subscription(&self) -> Subscription<Self::Message> {
        ipc::subscription().map(VCGUIMessage::IPCEvent)
    }

    fn view(&self) -> Element<Self::Message> {
        let underlay: Element<_> = column![
            header(),
            row![
                sidebar(),
                container(
                    button(
                        text("Create Workspace")
                        .horizontal_alignment(Horizontal::Center)
                    )
                    .on_press(VCGUIMessage::SetModal(Modals::CreateNewWorkspace))
                )
                .center_y()
                .center_x()
                .width(Length::Fill)
                .height(Length::Fill),
            ]
            .width(Length::Fill)
            .height(Length::Fill)     
        ]            
        .width(Length::Fill)
        .height(Length::Fill)
        .into();

        let overlay = match &self.modal {
            Modals::None => None,
            Modals::CreateNewWorkspace => Some(CreateWorkspace::new()),
        };

        modal(underlay, overlay)
            .backdrop(VCGUIMessage::SetModal(Modals::None))
            .on_esc(VCGUIMessage::SetModal(Modals::None))
            .align_y(Vertical::Center)
            .into()
    }
}

