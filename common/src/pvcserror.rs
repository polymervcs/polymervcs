#[cfg(feature = "non-wasm")]
use axum::{extract::multipart::MultipartError, response::{IntoResponse, Response}, Json};
#[cfg(feature = "non-wasm")]
use reqwest::StatusCode;
#[cfg(feature = "non-wasm")]
use serde::Serialize;
use thiserror::Error;
#[cfg(feature = "non-wasm")]
use tracing::subscriber::SetGlobalDefaultError;
use validator::ValidationErrors;

#[derive(Debug, Error)]
pub enum PVCSError {
    #[error("Blob Error")]
    BlobError,
    #[error("Repo Error :{0}")]
    RepositoryError(String),
    #[error("Branch Error")]
    BranchError(String),
    #[error("Commit Error")]
    CommitError(String),
    #[error("Command Error")]
    CommandError(String),
    #[error("Create Workspace Error")]
    CreateWorkspace(String),
    #[error("Diff Error")]
    DiffError(String),
    #[error("Find Error")]
    FindError(String),
    #[error("Lock Error")]
    LockError(String),
    #[error("Merge Error")]
    MergeError(String),
    #[error("Merge Resolve Error")]
    MergeResolveError(String),
    #[cfg(feature = "server")]
    #[error("ObjectStore Error")]
    ObjectStoreError(#[from] object_store::Error),
    #[cfg(feature = "server")]
    #[error("ObjectStore Path Error")]
    ObjectStorePathError(#[from] object_store::path::Error),
    #[error("Path Error")]
    PathError(String),
    #[error("Session Error")]
    SessionError,
    #[error("Switch Branch Error")]
    SwitchCommitError(String),
    #[error("Switch Branch Has Pending Changes Error")]
    SwitchHasPendingChangesError,
    #[error("User Already Exists Error")]
    UserAlreadyExistsError,
    #[error("User Credentials Error")]
    UserCredentialsError,
    #[error("User Password Error")]
    UserPasswordError,
    #[error("Workspace Watcher Error")]
    WorkspaceWatcherError(String),

    #[error("IO Error")]
    IOError(#[from] std::io::Error),

    #[cfg(feature = "non-wasm")]
    #[error(transparent)]
    ToastyError(#[from] toasty::Error),
    #[cfg(feature = "non-wasm")]
    #[error(transparent)]
    NotifyError(#[from] notify::Error),
    #[cfg(feature = "non-wasm")]
    #[error(transparent)]
    ReqwestError(#[from] reqwest::Error),
    #[cfg(feature = "non-wasm")]
    #[error(transparent)]
    TursoSyncError(#[from] turso::Error),
    #[error(transparent)]
    SerdeJsonError(#[from] serde_json::Error),
    #[error(transparent)]
    URLParseError(#[from] url::ParseError),
    #[cfg(feature = "non-wasm")]
    #[error(transparent)]
    MultipartError(#[from] MultipartError),
    #[error(transparent)]
    ValidationErrors(#[from] ValidationErrors),
    #[cfg(feature = "non-wasm")]
    #[error(transparent)]
    SetGlobalDefaultError(#[from] SetGlobalDefaultError),
}

#[cfg(feature = "non-wasm")]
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
