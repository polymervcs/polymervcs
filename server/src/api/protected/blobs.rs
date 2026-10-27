#[cfg(feature = "server")]
use std::path::PathBuf;

#[cfg(feature = "server")]
use common::auth::IAuth;
use common::db::blob::BlobId;
#[cfg(feature = "server")]
use common::{MAX_BLOBS_PER_REQUEST, db::blob::Blob};
#[cfg(feature = "server")]
use dioxus::fullstack::{extract::Extension, HttpError, TypedHeader, headers::{Authorization, authorization::Bearer}};
use dioxus::{fullstack::ByteStream, prelude::*,};
#[cfg(feature = "server")]
use futures_util::StreamExt;

#[cfg(feature = "server")]
use crate::serverstate::{ServerAuth, ServerBlobStorage};

#[cfg(feature = "server")]
const CONCURRENT_BLOB_READS: usize = 16;

#[post("/api/v1/blobs",
    Extension(auth): Extension<ServerAuth>,
    Extension(blob_storage): Extension<ServerBlobStorage>,
    Extension(current_dir): Extension<PathBuf>,
    TypedHeader(bearer): TypedHeader<Authorization<Bearer>>
)]
pub(crate) async fn post_blobs(blob_ids: Vec<BlobId>) -> Result<ByteStream, anyhow::Error> {
    auth.authorize_download_blobs(&bearer).await?;

    if blob_ids.len() > MAX_BLOBS_PER_REQUEST {
        return Err(HttpError::new(StatusCode::BAD_REQUEST, format!("At most {MAX_BLOBS_PER_REQUEST} blobs can be requested at once")).into());
    }

    let frames = futures_util::stream::iter(blob_ids)
        .map(move |blob_id| {
            let blob_storage = blob_storage.clone();
            let current_dir = current_dir.clone();
            async move { (blob_id, blob_storage.read_blob(&current_dir, &blob_id).await) }
        })
        .buffer_unordered(CONCURRENT_BLOB_READS)
        .filter_map(|(blob_id, result)| async move {
            match result {
                Ok(Some(bytes)) => Some(Ok(Blob::encode_frame(&bytes))),
                Ok(None) => {
                    warn!("Blob {blob_id} was requested but not found");
                    None
                },
                Err(err) => {
                    error!("Failed to read blob {blob_id}: {err}");
                    Some(Err(err))
                },
            }
        });

    Ok(ByteStream::from(frames))
}
