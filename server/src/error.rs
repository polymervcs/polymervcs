use serde::Serialize;
use std::convert::Infallible;
use thiserror::Error;
use warp::{http::StatusCode, reply::{json, with_status}, Rejection, Reply};

#[derive(Error, Debug)]
pub enum Error {
    #[error("DB Error")]
    DBError(#[from] native_db::db_type::Error),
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
}

#[derive(Serialize, Debug)]
struct ErrorResponse {
    message: String,
    status: String,
}

impl warp::reject::Reject for Error {}

pub async fn handle_rejection(err: Rejection) -> std::result::Result<impl Reply, Infallible> {
    let (code, message) = if err.is_not_found() {
        (StatusCode::NOT_FOUND, "Not Found".to_string())
    } else if let Some(e) = err.find::<Error>() {
        match e {
            Error::WrongCredentialsError => (StatusCode::FORBIDDEN, e.to_string()),
            _ => (StatusCode::BAD_REQUEST, e.to_string()),
        }
    } else if err.find::<warp::reject::MethodNotAllowed>().is_some() {
        (
            StatusCode::METHOD_NOT_ALLOWED,
            "Method Not Allowed".to_string(),
        )
    } else {
        eprintln!("unhandled error: {:?}", err);
        (
            StatusCode::INTERNAL_SERVER_ERROR,
            "Internal Server Error".to_string(),
        )
    };

    let json = json(&ErrorResponse {
        status: code.to_string(),
        message,
    });

    Ok(with_status(json, code))
}
