use std::sync::Arc;

use atomic_take::AtomicTake;
use bytes::Bytes;
use native_db::db_type;
use tokio::sync::oneshot;

#[derive(Clone, Debug)]
pub enum AppMessage{ 
    Download,
    AddFile {
        responder: Arc<AtomicTake<oneshot::Sender<Result<(), db_type::Error>>>>,
        path: String,
        bytes: Bytes,
    },    
    Quit
}