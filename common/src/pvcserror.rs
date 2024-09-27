use axum::{extract::multipart::MultipartError, response::{IntoResponse, Response}, Json};
use reqwest::StatusCode;
use serde::Serialize;
use thiserror::Error;

use crate::db::op::commit::CommitArgsBuilderError;

#[derive(Debug, Error)]
pub enum PVCSError {
    #[error("Blob Error")]
    BlobError,
    #[error("DB Error")]
    DBError(#[from] native_db::db_type::Error),
    #[error("Bincode Error")]
    BincodeError(#[from] Box<bincode::ErrorKind>),
    #[error("DB Metadata Error")]
    RepositoryError,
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
    #[error(transparent)]
    CommitArgsBuilderError(#[from] CommitArgsBuilderError),
    #[error("Command Error")]
    CommandError(String),
    #[error("Find Error")]
    FindError(String),
    #[error("Lock Error")]
    LockError(String),
    #[error("Merge Error")]
    MergeError(String),
    #[error("Merge Resolve Error")]
    MergeResolveError(String),
    #[error("Session Error")]
    SessionError,
    #[error("Switch Error")]
    SwitchError(String),
    #[error("User Already Exists Error")]
    UserAlreadyExistsError,
    #[error("User Credentials Error")]
    UserCredentialsError,
    #[error("User Password Error")]
    UserPasswordError,   
    #[error("Workspace Watcher Error")]
    WorkspaceWatcherError(String),
    #[error(transparent)]
    ReqwestError(#[from] reqwest::Error),
    #[error(transparent)]
    SerdeJsonError(#[from] serde_json::Error),
    #[error(transparent)]
    MultipartError(#[from] MultipartError),
    #[error("Polymer VCS URL Error: {0}")]
    PolymerVCSUrlError(String),
    #[error(transparent)]
    URLParseError(#[from] url::ParseError)
}

impl IntoResponse for PVCSError {
    fn into_response(self) -> Response {
        #[derive(Serialize)]
        struct ErrorResponse {
            message: String,
        }

        let (status, message) = match self {
            PVCSError::BranchError(err) => (StatusCode::CONFLICT, err.to_string()),
            PVCSError::FindError(err) => (StatusCode::NOT_FOUND, err.to_string()),
            PVCSError::UserAlreadyExistsError => (StatusCode::CONFLICT, "user aleady exists".to_owned()),
            PVCSError::UserCredentialsError => (StatusCode::FORBIDDEN, "incorrect credentials".to_owned()),
            PVCSError::UserPasswordError => (StatusCode::INTERNAL_SERVER_ERROR, "password could not be processed".to_owned()),
            _ => (StatusCode::INTERNAL_SERVER_ERROR, "interal server error".to_owned()),            
        };

        (status, Json(ErrorResponse{ message })).into_response()
    }
}