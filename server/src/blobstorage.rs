use std::path::PathBuf;

use common::{blobs_dir, pvcserror::PVCSError};
use dioxus::{logger::tracing, prelude::*};
use object_store::{aws::{AmazonS3, AmazonS3Builder}};

use crate::serverconfig::s3config::S3;

// client and prefix are only read by the api/protected routes that are
// still disabled in api/protected/mod.rs
#[allow(dead_code)]
#[derive(Clone)]
pub enum BlobStorage {
    Local,
    S3 {
        client: AmazonS3,
        prefix: Option<String>,
    },
}

pub(crate) async fn build_blob_storage(current_dir: &PathBuf, config: &Option<S3>) -> Result<BlobStorage, PVCSError> {
    let Some(config) = config else {
        tracing::info!("Blob Storage: Disk");
        tracing::info!("  Dir: {:?}", blobs_dir(current_dir));
        return Ok(BlobStorage::Local);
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

    tracing::info!("Blob Storage: S3");
    tracing::info!("  Endpoint: {}", config.endpoint);
    if let Some(region) = &config.region {
        tracing::info!("  Region: {}", region);
    }
    tracing::info!("  Bucket: {}", config.bucket_name);
    if let Some(prefix) = &config.prefix {
        tracing::info!("  Prefix: {}", prefix);
    }

    Ok(BlobStorage::S3 { client, prefix: config.prefix.clone()})
}
