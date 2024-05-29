pub mod ipc;

use common::ipc::ipcmessage::IPCMessage;
pub use ipc::init;

pub type IPCSender = remoc::rch::base::Sender<IPCMessage, remoc::codec::Bincode>;
pub type IPCReceiver = remoc::rch::base::Receiver<IPCMessage, remoc::codec::Bincode>;