use std::sync::Arc;

use atomic_take::AtomicTake;
use bytes::{Bytes, BytesMut};
use dokan::FileInfo;
use native_db::db_type;
use tokio::sync::oneshot;

use crate::db::blob::Blob;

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