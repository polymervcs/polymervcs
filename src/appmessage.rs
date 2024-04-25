use std::sync::Arc;

use atomic_take::AtomicTake;
use bytes::Bytes;
use dokan::FileInfo;
use native_db::db_type;
use tokio::sync::oneshot;

type Responder<T> = Arc<AtomicTake<oneshot::Sender<Result<T, db_type::Error>>>>;

#[derive(Clone, Debug)]
pub enum AppMessage{ 
    // Version Control
    CommitAddFile {
        responder: Responder<()>,
        path: String,
        bytes: Bytes,
    },
    CommitDeleteFile {
        responder: Responder<()>,
        path: String
    },
    CommitChangeFile {
        responder: Responder<()>,
        path: String
    },

    // Workspace Filesystem
    ReadFile {
        responder: Responder<Bytes>,
        path: String,
        buffer_length: usize,
        offset: usize
    },
    WriteFile {
        responder: Responder<usize>,
        path: String,
        buffer: Bytes,
        offset: usize
    },
    DeleteFile {
        responder: Responder<bool>,
        path: String,
    },
    CloseFile {
        responder: Responder<()>,
        path: String,
    },
    GetFileInfo {
        responder: Responder<FileInfo>,
        path: String,
    },
    SetFileTime {
        responder: Responder<()>,
        path: String,
    },

    // Server
    Download,

    Quit,
}