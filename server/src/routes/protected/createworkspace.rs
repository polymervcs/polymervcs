use axum::{body::Body, debug_handler, http::header, response::IntoResponse, routing::get, Router};
use axum_extra::TypedHeader;
use common::{pvcserror::PVCSError, DATABASE_DIR, DB_PATH, PVCS_ROOT_DIR};
use headers::{authorization::Bearer, Authorization};
use tokio_util::io::ReaderStream;

use crate::{routes::protected::user::user, AppState};

pub fn create_workspace_router(state: AppState) -> Router<> {
    Router::new().route("/create-workspace", get(get_create_workspace)).with_state(state)
}

#[debug_handler]
async fn get_create_workspace(TypedHeader(Authorization(bearer)): TypedHeader<Authorization<Bearer>>) -> Result<impl IntoResponse, PVCSError> {
    let _ = user(bearer.token()).await?;
    let db_path = std::env::current_dir().unwrap().join(PVCS_ROOT_DIR).join(DATABASE_DIR).join(DB_PATH);
    let file = tokio::fs::File::open(db_path).await?;
    let stream = ReaderStream::new(file);
    let body = Body::from_stream(stream);
    let headers = [
        (header::CONTENT_TYPE, "application/octet-stream"),
        (header::CONTENT_DISPOSITION, "attachment; filename=\"snapshot\""),
    ];

    Ok((headers, body))
}
