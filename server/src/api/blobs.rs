#[cfg(feature = "server")]
use std::path::PathBuf;

#[cfg(feature = "server")]
use dioxus::fullstack::{axum_core::body::Body, extract::Extension,};
use dioxus::{fullstack::FileStream, prelude::*,};

#[cfg(feature = "server")]
use crate::{blobstorage::BlobStorage, serverstate::ServerBlobStorage};

#[get("/api/v1/blobs/{a}/{b}/{c}/{d}/{rest}",
    Extension(blob_storage): Extension<ServerBlobStorage>,
    Extension(current_dir): Extension<PathBuf>,
)]
pub(crate) async fn get_blob(a: String, b: String, c: String, d: String, rest: String) -> Result<FileStream, anyhow::Error> {
    let blob_path: std::path::PathBuf = [a, b, c, d, rest].into_iter().collect();

    match &*blob_storage {
        BlobStorage::Local => {
            let full_path = common::blobs_dir(&current_dir).join(blob_path);
            Ok(FileStream::from_path(full_path).await?)
        },
        BlobStorage::S3 { client, prefix } => {
            use object_store::ObjectStoreExt;

            let path = match prefix {
                Some(prefix) => format!("{prefix}/{}", blob_path.display()),
                None => blob_path.display().to_string(),
            };
            let path = object_store::path::Path::parse(path)?;

            let bytes = client.get(&path).await?.bytes().await?;
            let size = bytes.len() as u64;
            let file_name = blob_path.file_name().and_then(|name| name.to_str()).unwrap_or("blob").to_string();
            let body = Body::from(bytes).into_data_stream();

            Ok(FileStream::from_raw(file_name, Some(size), "application/octet-stream".to_string(), body))
        },
    }
}
