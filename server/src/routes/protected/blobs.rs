use axum::{debug_handler, extract::{Path, State}, http::Uri, response::IntoResponse, routing::get, Router};
use axum_extra::response::FileStream;
use common::{blobs_dir, pvcserror::PVCSError};
use tokio::fs::File;
use tokio_util::io::ReaderStream;

use crate::AppState;

pub fn blobs_router(state: AppState) -> Router<> {
    Router::new().route("/blobs/{*blob}", get(get_blob).with_state(state))
}

#[debug_handler]
async fn get_blob(
    //TypedHeader(Authorization(bearer)): TypedHeader<Authorization<Bearer>>,
    State(state): State<AppState>,
    Path(path): Path<String>
) -> Result<impl IntoResponse, PVCSError> {
    //let _ = user(bearer.token()).await?;
    
    let blob_path = blobs_dir(&state.current_dir).join(path);
    tracing::debug!("blob_path: {:?}", blob_path);

    Ok(FileStream::<ReaderStream<File>>::from_path(blob_path)
        .await
        .map_err(|err| PVCSError::IOError(err)))
}