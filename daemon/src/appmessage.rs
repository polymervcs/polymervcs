use std::sync::Arc;

use atomic_take::AtomicTake;
use common::vcerror::VCError;
use tokio::sync::oneshot;

use crate::{db::databaserequestmessage::DatabaseRequestMessage, dbfs::filesystemmessage::FilesystemMessage};

pub type Responder<T> = Arc<AtomicTake<oneshot::Sender<Result<T, VCError>>>>;

#[derive(Clone, Debug)]
pub enum AppMessage{
    // Version Control
    Commit {
        responder: Responder<()>,
    },

    DatabaseRequest(DatabaseRequestMessage),
    Filesystem(FilesystemMessage),
    
    // Server
    Download,

    Quit,
}