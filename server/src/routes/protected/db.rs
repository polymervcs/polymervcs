use axum::{debug_handler, extract::State, response::IntoResponse, routing::get, Router};
use axum_extra::{response::FileStream, TypedHeader};
use common::{db::MODELS, pvcserror::PVCSError};
use headers::{authorization::Bearer, Authorization};
use tempfile::TempDir;
use tokio::fs::File;
use tokio_util::io::ReaderStream;

use crate::AppState;

use super::user::user;

pub fn db(state: AppState) -> Router<> {
    Router::new().route("/db", get(get_db)).with_state(state)
}

#[debug_handler]
async fn get_db(
    TypedHeader(Authorization(bearer)): TypedHeader<Authorization<Bearer>>,
    State(state): State<AppState>,
) -> Result<impl IntoResponse, PVCSError> {
    let _ = user(bearer.token()).await?;
    let db = &state.db.0;

    let temp_file = TempDir::new().unwrap().into_path().join("db");
    let _ = db.snapshot(&MODELS, &temp_file);

    Ok(FileStream::<ReaderStream<File>>::from_path(temp_file)
        .await
        .map_err(|err| PVCSError::IOError(err)))
}
