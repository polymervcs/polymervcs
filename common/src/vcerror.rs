use std::io;

use native_db::db_type;
use thiserror::Error;

#[derive(Debug, Error)]
pub enum VCError {
    #[error("IO Error")]
    IOError(#[from] io::Error),
    #[error("Commit Error")]
    CommitError(String),
    #[error("Database Error: {0}")]
    DatabaseError(#[from] db_type::Error),
    #[error("Find Error")]
    FindError(String),
    #[error("Lock Error")]
    LockError(String),
    #[error("Merge Error")]
    MergeError(String),
    #[error("Switch Error")]
    SwitchError(String),
}