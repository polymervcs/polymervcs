use std::sync::Arc;

use atomic_take::AtomicTake;
use bytes::Bytes;
use dokan::{CreateFileInfo, FileInfo, OperationResult, IO_SECURITY_CONTEXT};
use tokio::sync::oneshot;
use winapi::um::winnt::ACCESS_MASK;

use crate::{dbfs::windows::securitydescriptor::SecurityDescriptor, vcerror::VCError};

type Responder<T> = Arc<AtomicTake<oneshot::Sender<Result<T, VCError>>>>;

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
    Createfile {
        responder: Responder<Result<dokan::CreateFileInfo<()>, VCError>>,
        path: String,
        security_descriptor: SecurityDescriptor,
		desired_access: ACCESS_MASK,
		file_attributes: u32,
		share_access: u32,
		create_disposition: u32,
		create_options: u32,
    },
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