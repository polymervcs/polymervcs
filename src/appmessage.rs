use std::sync::Arc;

use atomic_take::AtomicTake;
use bytes::Bytes;
use dokan::{FileInfo, FindData, FindStreamData, OperationResult};
use tokio::sync::oneshot;
use winapi::um::winnt::{self, ACCESS_MASK};

use crate::{dbfs::windows::{readfilebuffer::ReadFileBuffer, requestertoken::RequesterToken, securitydescriptor::SecurityDescriptor}, vcerror::VCError};


pub type Responder<T> = Arc<AtomicTake<oneshot::Sender<Result<T, VCError>>>>;

#[derive(Clone, Debug)]
pub enum AppMessage{
    // Version Control
    Commit {
        responder: Responder<()>,
    },

    // Workspace Filesystem
    Createfile {
        responder: Responder<dokan::CreateFileInfo<()>>,
        path: String,
        security_descriptor: SecurityDescriptor,
		desired_access: ACCESS_MASK,
		file_attributes: u32,
		share_access: u32,
		create_disposition: u32,
		create_options: u32,
        requester_token: RequesterToken,
    },
    Cleanup {
        responder: Responder<()>,
        path: String,
        delete: bool,
    },
    ReadFile {
        responder: Responder<usize>,
        path: String,
        read_file_bufffer: ReadFileBuffer,
        offset: usize
    },
    WriteFile {
        responder: Responder<usize>,
        path: String,
        buffer: Bytes,
        offset: usize
    },
    SetEndOfFile {
        responder: Responder<()>,
        path: String,
        offset: i64,
    },
    SetAllocationSize {
        responder: Responder<()>,
        path: String,
        size: i64,
    },
    DeleteFile {
        responder: Responder<bool>,
        path: String,
    },
    DeleteDirectory {
        responder: Responder<()>,
        path: String,
    },
    MoveFile {
        responder: Responder<()>,
        file_name: String,
		new_file_name: String,
		replace_if_existing: bool,
    },
    CloseFile {
        responder: Responder<()>,
        path: String,
    },
    GetFileInfo {
        responder: Responder<FileInfo>,
        path: String,
    },
    SetFileAttributes {
        responder: Responder<()>,
        path: String,
        file_attributes: u32,
    },
    SetFileTime {
        responder: Responder<()>,
        path: String,
    },
    FindFiles {
        responder: Responder<Vec<FindData>>,
        path: String,
    },
    GetFileSecurity {
        responder: Responder<SecurityDescriptor>,
        path: String,
    },
    SetFileSecurity {
        responder: Responder<()>,
        path: String,
        security_information: u32,
		security_descriptor: SecurityDescriptor,
    },
    // Server
    Download,

    Quit,
}