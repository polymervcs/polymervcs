mod ipc;
mod vcguimessage;

mod widgets;

use std::sync::Arc;

use common::{db::op::create::create, ipc::WorkspaceWatcherIPCSender};

use iced::{alignment::{Horizontal, Vertical}, executor, font, widget::{button, column, container, row, text}, Application, Command, Element, Length, Settings, Subscription, Theme};
use iced_aw::{modal, TabLabel, Tabs};
use vcguimessage::{TabId, VCGUIMessage};
use widgets::{createworkspace::CreateWorkspace, modals::Modals};



fn main() -> Result<(), iced::Error>{
    VCGUI::run(Settings::default())
}

#[derive(Debug)]
struct VCGUI {
    ipc_tx: Option<Arc<WorkspaceWatcherIPCSender>>,
    modal: Modals,
    active_tab: TabId,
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
                active_tab: TabId::Home,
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
            VCGUIMessage::OpenTab(tab_id) => {
                self.active_tab = tab_id;
                Command::none()
            },
            VCGUIMessage::CloseTab(_) => Command::none(),
        }   
    }

    fn subscription(&self) -> Subscription<Self::Message> {
        ipc::subscription().map(VCGUIMessage::IPCEvent)
    }

    fn view(&self) -> Element<Self::Message> {
        let home_container = container(
            button(
                text("Create Workspace")
                .horizontal_alignment(Horizontal::Center)
            )
            .on_press(VCGUIMessage::SetModal(Modals::CreateNewWorkspace))
        )
        .center_y()
        .center_x()
        .width(Length::Fill)
        .height(Length::Fill);        
        
        let underlay: Element<_> = Tabs::new(VCGUIMessage::OpenTab)
            .tab_icon_position(iced_aw::tabs::Position::Bottom)
            .tab_bar_position(iced_aw::TabBarPosition::Top)
            .on_close(VCGUIMessage::CloseTab)
            .push(TabId::Home, TabLabel::Text("Home".to_owned()), home_container)
            .push(TabId::Repository, TabLabel::Text("Repository".to_owned()), container(text("")))
            .push(TabId::Branch, TabLabel::Text("Branch".to_owned()), container(text("")))
            .push(TabId::Settings, TabLabel::Text("Settings".to_owned()), container(text("")))
            .width(Length::Fill)
            .height(Length::Fill)
            .set_active_tab(&self.active_tab)            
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

