use thiserror::Error;

#[derive(Debug, Error)]
pub enum PVCSError {
    #[error("Blob Error")]
    BlobError,
    #[error("DB Error")]
    DBError(#[from] native_db::db_type::Error),
    #[error("DB Metadata Error")]
    DBMetadataError,
    #[error("IO Error")]
    IOError(#[from] std::io::Error),
    #[error("Notify Error")]
    NotifyError(#[from] notify::Error),
    #[error("Toml Deserialize Error")]
    TomlDeError(#[from] toml::de::Error),
    #[error("Branch Error")]
    BranchError(String),
    #[error("Commit Error")]
    CommitError(String),
    #[error("Find Error")]
    FindError(String),
    #[error("Lock Error")]
    LockError(String),
    #[error("Merge Error")]
    MergeError(String),
    #[error("Password Error")]
    PasswordError(String),
    #[error("Switch Error")]
    SwitchError(String),
    #[error("User Error")]
    UserError(String),
    #[error("Workspace Watcher Error")]
    WorkspaceWatcherError(String),
    #[error(transparent)]
    ReqwestError(#[from] reqwest::Error),
}
