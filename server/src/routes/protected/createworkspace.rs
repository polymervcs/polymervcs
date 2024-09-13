use axum::{body::Body, debug_handler, extract::State, http::header, response::IntoResponse, routing::get, Router};
use axum_extra::TypedHeader;
use common::{db::MODELS, pvcserror::PVCSError};
use headers::{authorization::Bearer, Authorization};
use tokio_util::io::ReaderStream;

use crate::{routes::protected::user::user, AppState};

pub fn create_workspace_router(state: AppState) -> Router<> {
    Router::new().route("/create-workspace", get(get_create_workspace)).with_state(state)
}

#[debug_handler]
async fn get_create_workspace(TypedHeader(Authorization(bearer)): TypedHeader<Authorization<Bearer>>, State(state): State<AppState>) -> Result<impl IntoResponse, PVCSError> {
    let _ = user(bearer.token()).await?;
    let db = &state.db.0;

    let dir = tempfile::tempdir()?;
    let path = dir.path().join("snapshot");

    let _ = db.snapshot(&MODELS, &path)?;

    let file = tokio::fs::File::open(path).await?;
    let stream = ReaderStream::new(file);
    let body = Body::from_stream(stream);
    let headers = [
        (header::CONTENT_TYPE, "application/octet-stream"),
        (header::CONTENT_DISPOSITION, "attachment; filename=\"snapshot\""),
    ];

    Ok((headers, body))
}
