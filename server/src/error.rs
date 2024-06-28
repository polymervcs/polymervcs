use axum::{http::StatusCode, response::{IntoResponse, Response}, Json};
use serde_json::json;
use thiserror::Error;

#[derive(Error, Debug)]
pub enum Error {
    #[error(transparent)]
    DBError(#[from] native_db::db_type::Error),
    #[error(transparent)]
    IOError(#[from] std::io::Error),
    #[error("User already exists credentials")]
    UserAlreadyExistsError,
    #[error("wrong credentials")]
    WrongCredentialsError,
    #[error("no session header")]
    NoSessionHeaderError,
    #[error("invalid session header")]
    InvalidSessionHeaderError,
    #[error("session header")]
    SessionError,
    #[error("Internal Password Error")]
    PasswordError,
}

impl IntoResponse for Error {
    fn into_response(self) -> Response {
        let (status, message) = match self {
            _ => (StatusCode::INTERNAL_SERVER_ERROR, "Something went wrong".to_owned())
        };

        let payload = json!({
            "message": message,
            "origin": "with_rejection"
        });

        (status, Json(payload)).into_response()
    }
}
