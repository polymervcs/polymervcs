use axum::{http::StatusCode, response::{IntoResponse, Response}, Json};
use serde::Serialize;
use thiserror::Error;

#[derive(Error, Debug)]
pub enum Error {
    #[error(transparent)]
    DBError(#[from] native_db::db_type::Error),
    #[error(transparent)]
    IOError(#[from] std::io::Error),
    #[error("Find Error")]
    FindError(String),
    #[error("User already exists credentials")]
    UserAlreadyExistsError,
    #[error("wrong credentials")]
    WrongCredentialsError,
    #[error("Internal Password Error")]
    PasswordError,
}

impl IntoResponse for Error {
    fn into_response(self) -> Response {
        #[derive(Serialize)]
        struct ErrorResponse {
            message: String,
        }

        let (status, message) = match self {
            Error::DBError(err) => (StatusCode::INTERNAL_SERVER_ERROR, err.to_string()),
            Error::IOError(err) => (StatusCode::INTERNAL_SERVER_ERROR, err.to_string()),
            Error::FindError(err) => (StatusCode::NOT_FOUND, err.to_string()),
            Error::UserAlreadyExistsError => (StatusCode::CONFLICT, "user aleady exists".to_owned()),
            Error::WrongCredentialsError => (StatusCode::FORBIDDEN, "incorrect credentials".to_owned()),
            Error::PasswordError => (StatusCode::INTERNAL_SERVER_ERROR, "password could not be processed".to_owned()),
        };

        (status, Json(ErrorResponse{ message })).into_response()
    }
}
