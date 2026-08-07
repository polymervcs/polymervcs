
use axum::{Router, body::Body, debug_handler, extract::{Path, State}, response::{IntoResponse, Response}, routing::get};
use axum_extra::response::FileStream;
use common::{blobs_dir, pvcserror::PVCSError};
use object_store::ObjectStoreExt;
use reqwest::{StatusCode, header};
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
    
    match state.blob_storage {
        crate::BlobStorage::Local => {
            let blob_path = blobs_dir(&state.current_dir).join(path);
            Ok(FileStream::<ReaderStream<File>>::from_path(blob_path)
                .await
                .map_err(|err| PVCSError::IOError(err))
                .into_response())
        },
        crate::BlobStorage::S3 { client, prefix } => {
            let path = if let Some(prefix) = prefix { format!("{}/{}", prefix, path) } else { path };
            let path = object_store::path::Path::parse(path)?;

            let bytes = client.get(&path).await?.bytes().await?;
            let file_name = path.filename().map(|p| String::from(p));

            let mut resp = Response::builder().header(header::CONTENT_TYPE, "application/octet-stream");
            if let Some(file_name) = file_name {
                resp = resp.header(header::CONTENT_DISPOSITION, format!("attachment; filename=\"{file_name}\""),);
            }
            resp = resp.header(header::CONTENT_LENGTH, bytes.len());

            Ok(resp.body(Body::from(bytes))
                .unwrap_or_else(|e| {
                    (StatusCode::INTERNAL_SERVER_ERROR, format!("build FileStream responsec error: {e}"),)
                    .into_response()}
                )
            )
        },
    }    
}