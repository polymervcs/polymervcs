mod ipc;
mod vcguimessage;

mod views;
mod widgets;

use std::{path::PathBuf, sync::Arc};

use common::{client::{createworkspace::create_workspace, login::login}, ipc::WorkspaceWatcherIPCSender, localconfig::localconfig};

use iced::{executor, font, Application, Command, Element, Settings, Subscription, Theme};
use vcguimessage::VCGUIMessage;
use views::{intro::Intro, workspace::Workspace};

fn main() -> Result<(), iced::Error>{
    VCGUI::run(Settings::default())
}

#[derive(Debug, Clone)]
pub enum View {
    Intro,
    Workspace(PathBuf),
}

#[derive(Debug)]
struct VCGUI {
    ipc_tx: Option<Arc<WorkspaceWatcherIPCSender>>,

    active_view: View
}

impl Application for VCGUI {
    type Message = VCGUIMessage;
    type Theme = Theme;
    type Executor = executor::Default;
    type Flags = ();

    fn new(_: Self::Flags) -> (Self, Command<VCGUIMessage>) {
        let config = localconfig::read(&localconfig::path()).unwrap();
        let active_view = match config.last_opened_workspace {
            Some(last_opened_workspace) => View::Workspace(last_opened_workspace),
            None => View::Intro,
        };        
        
        (
            Self { 
                ipc_tx: None,
                active_view
            },  
            font::load(iced_aw::BOOTSTRAP_FONT_BYTES).map(VCGUIMessage::IconFontLoaded),
        )
    }

    fn title(&self) -> String { "VCGUI".to_owned() }

    fn update(&mut self, msg: VCGUIMessage) -> Command<VCGUIMessage> {
        match msg {
            VCGUIMessage::None => Command::none(),
            VCGUIMessage::IconFontLoaded(_) => Command::none(),
            VCGUIMessage::IPCEvent(evt) => {
                match evt {
                    ipc::IPCEvent::Connected(ipc_tx) => {
                        self.ipc_tx = Some(ipc_tx);
                    },
                    ipc::IPCEvent::WorkspaceUpdated => {},
                }
                Command::none()
            }
            VCGUIMessage::Login((url, email, password)) => {
                Command::perform(async move {
                    if let Err(err) = login(url, email, password).await {
                        eprintln!("{:?}", err);
                    } 
                }, |_| VCGUIMessage::None)
            }
            VCGUIMessage::CreateWorkspace(args) => {
                Command::perform(async move {
                    if let Err(err) = create_workspace(args).await {
                        eprintln!("{:?}", err);
                    } 
                }, |_| VCGUIMessage::None)
            },
            VCGUIMessage::OpenWorkspace(workspace_path) => {
                let mut config = localconfig::read(&localconfig::path()).unwrap();
                config.last_opened_workspace = Some(workspace_path.clone());
                let _ = localconfig::write(&localconfig::path(), &config);

                self.active_view = View::Workspace(workspace_path);
                Command::none()
            },
            VCGUIMessage::CloseWorkspace => {
                let mut config = localconfig::read(&localconfig::path()).unwrap();
                config.last_opened_workspace = None;
                let _ = localconfig::write(&localconfig::path(), &config);

                self.active_view = View::Intro;
                Command::none()
            },
        }   
    }

    fn subscription(&self) -> Subscription<Self::Message> {
        ipc::subscription().map(VCGUIMessage::IPCEvent)
    }

    fn view(&self) -> Element<Self::Message> {
        match &self.active_view {
            View::Intro => {
                Intro::new(
                    VCGUIMessage::OpenWorkspace,
                    VCGUIMessage::CreateWorkspace,
                ).into()
            },
            View::Workspace(workspace_path) => {
                Workspace::new(
                    workspace_path.clone(),
                    VCGUIMessage::Login,
                    || VCGUIMessage::CloseWorkspace
                ).into()
            },
        }        
    }
}
