pub mod workspacewatcheripcmessage;

use workspacewatcheripcmessage::WorkspaceWatcherIPCMessage;

pub type WorkspaceWatcherIPCSender = remoc::rch::base::Sender<WorkspaceWatcherIPCMessage, remoc::codec::Bincode>;
pub type WorkspaceWatcherIPCReceiver = remoc::rch::base::Receiver<WorkspaceWatcherIPCMessage, remoc::codec::Bincode>;