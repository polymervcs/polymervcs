use std::{path::PathBuf, sync::Arc};

use common::{db::blob::{Blob, BlobId}, paths::server_blobs_dir};
use dioxus::prelude::*;
use object_store::{aws::{AmazonS3, AmazonS3Builder}};

use crate::{serverstate::ServerBlobStorage, serverconfig::s3config::S3};

#[derive(Clone)]
pub enum BlobStorage {
    Local,
    S3 {
        client: AmazonS3,
        prefix: Option<String>,
    },
}

impl BlobStorage {
    pub(crate) async fn write_blob(&self, server_dir: &PathBuf, blob: &Blob) -> Result<bool, anyhow::Error> {
        match self {
            BlobStorage::Local => {
                let path = server_blobs_dir(server_dir).join(blob.blob_id.path());
                if tokio::fs::try_exists(&path).await? {
                    return Ok(false);
                }
                tokio::fs::create_dir_all(path.parent().unwrap()).await?;
                tokio::fs::write(path, &blob.bytes).await?;
                Ok(true)
            },
            BlobStorage::S3 { client, prefix } => {
                use object_store::ObjectStoreExt;

                let path = object_store::path::Path::parse(blob.blob_id.s3_path(prefix))?;
                if client.head(&path).await.is_ok() {
                    return Ok(false);
                }
                client.put(&path, blob.bytes.clone().into()).await?;
                Ok(true)
            },
        }
    }

    pub(crate) async fn read_blob(&self, server_dir: &PathBuf, blob_id: &BlobId) -> Result<Option<Vec<u8>>, anyhow::Error> {
        match self {
            BlobStorage::Local => {
                let path = server_blobs_dir(server_dir).join(blob_id.path());
                match tokio::fs::read(&path).await {
                    Ok(bytes) => Ok(Some(bytes)),
                    Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(None),
                    Err(err) => Err(err.into()),
                }
            },
            BlobStorage::S3 { client, prefix } => {
                use object_store::ObjectStoreExt;

                let path = object_store::path::Path::parse(blob_id.s3_path(prefix))?;
                match client.get(&path).await {
                    Ok(result) => Ok(Some(result.bytes().await?.into())),
                    Err(object_store::Error::NotFound { .. }) => Ok(None),
                    Err(err) => Err(err.into()),
                }
            },
        }
    }

    pub(crate) async fn delete_blob(&self, server_dir: &PathBuf, blob_id: &BlobId) -> Result<(), anyhow::Error> {
        match self {
            BlobStorage::Local => {
                let path = server_blobs_dir(server_dir).join(blob_id.path());
                match tokio::fs::remove_file(&path).await {
                    Ok(()) => Ok(()),
                    Err(err) if err.kind() == std::io::ErrorKind::NotFound => Ok(()),
                    Err(err) => Err(err.into()),
                }
            },
            BlobStorage::S3 { client, prefix } => {
                use object_store::ObjectStoreExt;

                let path = object_store::path::Path::parse(blob_id.s3_path(prefix))?;
                match client.delete(&path).await {
                    Ok(()) => Ok(()),
                    Err(object_store::Error::NotFound { .. }) => Ok(()),
                    Err(err) => Err(err.into()),
                }
            },
        }
    }
}

pub(crate) async fn build_blob_storage(server_dir: &PathBuf, config: &Option<S3>) -> Result<ServerBlobStorage, anyhow::Error> {
    let Some(config) = config else {
        info!("Blob Storage: Disk");
        info!("  Dir: {:?}", server_blobs_dir(server_dir));
        return Ok(Arc::new(BlobStorage::Local));
    };

    let s3 = AmazonS3Builder::new()
        .with_endpoint(config.endpoint.clone())
        .with_bucket_name(config.bucket_name.clone())
        .with_access_key_id(config.access_key_id.clone())
        .with_secret_access_key(config.secret_access_key.clone());
    let s3 = if let Some(region) = &config.region {
        s3.with_region(region.clone())
    } else { s3 };

    let client = s3.build()?;

    info!("Blob Storage: S3");
    info!("  Endpoint: {}", config.endpoint);
    if let Some(region) = &config.region {
        info!("  Region: {}", region);
    }
    info!("  Bucket: {}", config.bucket_name);
    if let Some(prefix) = &config.prefix {
        info!("  Prefix: {}", prefix);
    }

    Ok(Arc::new(BlobStorage::S3 { client, prefix: config.prefix.clone()}))
}
