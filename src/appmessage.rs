use std::sync::Arc;

use atomic_take::AtomicTake;
use bytes::Bytes;
use dokan::FileInfo;
use native_db::db_type;
use tokio::sync::oneshot;

type Responder<T> = Arc<AtomicTake<oneshot::Sender<Result<T, db_type::Error>>>>;

#[derive(Clone, Debug)]
pub enum AppMessage{ 
    Download,
    AddFile {
        responder: Responder<()>,
        path: String,
        bytes: Bytes,
    },
    GetFileInfo {
        responder: Responder<FileInfo>,
        path: String,
    },
    SetFileTime {
        responder: Responder<()>,
        path: String,
    },
    Quit
}