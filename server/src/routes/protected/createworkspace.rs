use axum::{body::Body, debug_handler, http::header, response::IntoResponse, routing::get, Router};
use common::db::MODELS;
use tokio_util::io::ReaderStream;

use crate::{auth::backend::AuthSession, error::Error, AppState};

pub fn create_workspace_router() -> Router<AppState> {
    Router::new().route("/create-workspace", get(get_create_workspace))
}

#[debug_handler]
async fn get_create_workspace(auth_session: AuthSession) -> Result<impl IntoResponse, Error> {
    let db = auth_session.backend.db;

    let dir = tempfile::tempdir()?;
    let path = dir.path().join("snapshot");

    let _ = db.0.snapshot(&MODELS, &path)?;

    let file = tokio::fs::File::open(path).await?;
    let stream = ReaderStream::new(file);
    let body = Body::from_stream(stream);
    let headers = [
        (header::CONTENT_TYPE, "application/octet-stream"),
        (header::CONTENT_DISPOSITION, "attachment; filename=\"snapshot\""),
    ];

    Ok((headers, body))
}
