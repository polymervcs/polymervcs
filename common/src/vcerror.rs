use native_db::db_type;
use thiserror::Error;
use winapi::shared::ntdef::NTSTATUS;

#[derive(Debug, Error)]
pub enum VCError {
    #[error("Commit Error")]
    CommitError(String),
    #[error("Database Error: {0}")]
    DatabaseError(#[from] db_type::Error),
    #[error("Virtual Filesystem Error: {0}")]
    VFSError(NTSTATUS),
}