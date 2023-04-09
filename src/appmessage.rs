use std::sync::Arc;

use atomic_take::AtomicTake;
use bytes::Bytes;
use tokio::sync::oneshot;

#[derive(Clone, Debug)]
pub enum AppMessage{ 
    Download,
    Upload {
        responder: Arc<AtomicTake<oneshot::Sender<Result<(), ()>>>>,
        path: String,
        bytes: Bytes,
    },    
    Quit
}