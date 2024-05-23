use serde::{Deserialize, Serialize};

type Responder<T> = remoc::rch::oneshot::Sender<T>;

#[derive(Debug, Serialize, Deserialize)]
pub enum IPCMessage {
    WorkspaceNameRequest {
        responder: Responder<String>
    },
}