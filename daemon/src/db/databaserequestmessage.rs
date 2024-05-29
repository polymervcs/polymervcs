use std::sync::Arc;

use atomic_take::AtomicTake;
use common::vcerror::VCError;
use tokio::sync::oneshot;

pub type Responder<T> = Arc<AtomicTake<oneshot::Sender<Result<T, VCError>>>>;

#[derive(Clone, Debug)]
pub enum DatabaseRequestMessage {
    GetWorkspaceName {
        responder: Responder<String>
    },
}