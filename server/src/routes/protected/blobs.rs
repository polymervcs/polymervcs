use axum::{debug_handler, extract::State, http::Uri, response::IntoResponse, routing::get, Router};
use axum_extra::response::FileStream;
use common::pvcserror::PVCSError;
use tokio::fs::File;
use tokio_util::io::ReaderStream;

use crate::AppState;

pub fn blobs_router(state: AppState) -> Router<> {
    Router::new().route("/blobs", get(get_blob).with_state(state))
}

#[debug_handler]
async fn get_blob(
    //TypedHeader(Authorization(bearer)): TypedHeader<Authorization<Bearer>>,
    State(state): State<AppState>,
    uri: Uri
) -> Result<impl IntoResponse, PVCSError> {
    //let _ = user(bearer.token()).await?;
    
    let path = state.pvcs_dir.join(uri.path());
    println!("{:?}", &path);

    Ok(FileStream::<ReaderStream<File>>::from_path(path)
        .await
        .map_err(|err| PVCSError::IOError(err)))
}