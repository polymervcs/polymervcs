#[cfg(feature = "server")]
use std::path::PathBuf;

#[cfg(feature = "server")]
use common::db::blob::BlobId;
#[cfg(feature = "server")]
use dioxus::fullstack::{axum_core::body::Body, extract::Extension, HttpError};
use dioxus::{fullstack::FileStream, prelude::*,};

#[cfg(feature = "server")]
use crate::{blobstorage::BlobStorage, serverstate::ServerBlobStorage};

#[cfg(feature = "server")]
const BLOB_NOT_FOUND: &str = "Blob not found";

#[get("/api/v1/blobs/{blob_id}",
    Extension(blob_storage): Extension<ServerBlobStorage>,
    Extension(current_dir): Extension<PathBuf>,
)]
pub(crate) async fn get_blob(blob_id: String) -> Result<FileStream, anyhow::Error> {
    let Ok(blob_id) = blob_id.parse::<BlobId>() else {
        return Err(HttpError::new(StatusCode::BAD_REQUEST, "Invalid blob id").into());
    };
    let blob_path = blob_id.path();

    match &*blob_storage {
        BlobStorage::Local => {
            let full_path = common::blobs_dir(&current_dir).join(blob_path);
            match FileStream::from_path(full_path).await {
                Ok(file_stream) => Ok(file_stream),
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => Err(HttpError::new(StatusCode::NOT_FOUND, BLOB_NOT_FOUND).into()),
                Err(err) => Err(err.into()),
            }
        },
        BlobStorage::S3 { client, prefix } => {
            use object_store::ObjectStoreExt;

            let path = object_store::path::Path::parse(blob_id.s3_path(prefix))?;

            let bytes = match client.get(&path).await {
                Ok(result) => result.bytes().await?,
                Err(object_store::Error::NotFound { .. }) => return Err(HttpError::new(StatusCode::NOT_FOUND, BLOB_NOT_FOUND).into()),
                Err(err) => return Err(err.into()),
            };
            let size = bytes.len() as u64;
            let file_name = blob_path.file_name().and_then(|name| name.to_str()).unwrap_or("blob").to_string();
            let body = Body::from(bytes).into_data_stream();

            Ok(FileStream::from_raw(file_name, Some(size), "application/octet-stream".to_string(), body))
        },
    }
}
