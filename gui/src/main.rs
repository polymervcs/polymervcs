mod vcguimessage;

mod ipc;
mod widgets;

use std::sync::Arc;

use common::ipc::ipcmessage::IPCMessage;
use iced::{executor, widget::{column, container, row, text}, Application, Command, Element, Length, Settings, Theme};
use interprocess::local_socket::{tokio::{prelude::*, Stream}, GenericNamespaced,};
use remoc::{codec, rch};
use tokio::sync::RwLock;
use vcguimessage::VCGUIMessage;
use widgets::{header::header, sidebar::sidebar};

pub type IPCSender = rch::base::Sender<IPCMessage, codec::Bincode>;
pub type IPCReceiver = rch::base::Receiver<IPCMessage, codec::Bincode>;

#[tokio::main]
async fn main() -> Result<(), iced::Error>{
    
    let name = "example.sock".to_ns_name::<GenericNamespaced>().unwrap();
    let conn = match Stream::connect(name).await {
        Ok(conn) => conn,
        Err(err) => {
            eprintln!("{}", err);
            loop {}
        },
    };
    
    let (rx, tx) = conn.split();

    let (conn, ipc_sender, ipc_receiver): (_, IPCSender, IPCReceiver)
        = remoc::Connect::io(remoc::Cfg::default(), rx, tx).await.unwrap();
    
    tokio::spawn(conn);
    
    VCGUI::run(Settings::with_flags(VCFlags {
        ipc_sender: Arc::new(RwLock::new(ipc_sender)), 
        ipc_receiver: Arc::new(RwLock::new(ipc_receiver))
    }))
}

#[derive(Debug)]
struct VCFlags {
    pub ipc_sender: Arc<RwLock<IPCSender>>,
    pub ipc_receiver: Arc<RwLock<IPCReceiver>>,
}

#[derive(Debug)]
struct VCGUI {
    ipc_sender: Arc<RwLock<IPCSender>>,
    ipc_receiver: Arc<RwLock<IPCReceiver>>,

    workspace_name: String,
}

impl Application for VCGUI {
    type Message = VCGUIMessage;
    type Theme = Theme;
    type Executor = executor::Default;
    type Flags = VCFlags;

    fn new(flags: Self::Flags) -> (Self, Command<VCGUIMessage>) {        
        (
            Self { 
                ipc_receiver: flags.ipc_receiver.clone(),
                ipc_sender: flags.ipc_sender.clone(),
                workspace_name: "".to_owned()
            },
            Command::perform(ipc::get_workspace_name(flags.ipc_sender.clone()), VCGUIMessage::WorkspaceName)
        )
    }

    fn title(&self) -> String { "VCGUI".to_owned() }

    fn update(&mut self, msg: Self::Message) -> Command<Self::Message> {
        match msg {
            VCGUIMessage::WorkspaceName(workspace_name) => {
                self.workspace_name = workspace_name;
                Command::none()
            }
            VCGUIMessage::IPC(msg) => match msg {
                vcguimessage::IPC::Connected => {
                    Command::none()
                },
                vcguimessage::IPC::Disconnected => {
                    Command::none()
                },
            }
        }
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

