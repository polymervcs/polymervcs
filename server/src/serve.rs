use std::{path::PathBuf, sync::Arc};

use common::{blobs_dir, current_dir, db::{blobsize::BlobSize, branch::{Branch, BranchId}, repository::{Repository, RepositoryId}, user::UserId}, pvcserror::PVCSError};
use clap::Parser;
use dioxus::{logger::tracing, fullstack::routing::get, prelude::*, server::axum::{Extension, Router}};
use object_store::{aws::{AmazonS3, AmazonS3Builder}};

use crate::{api::heartbeat::get_heartbeat, command::Cli, login::Login, serverstate::ServerStateInner, uicomponents::app::App};

#[derive(Clone)]
pub enum BlobStorage {
    Local,
    S3 {
        client: AmazonS3,
        prefix: Option<String>,
    },
}

pub(crate) async fn serve() -> Result<Router, anyhow::Error> {
    tracing::info!("Starting Polymer VCS Server");

    let cli = Cli::parse();
    let current_dir = current_dir()?;

    //let db = open_db(&current_dir).await?;

    let server_state = Arc::new(ServerStateInner {
        current_dir,
        //db,
        blob_storage: build_blob_storage(&cli).await?,
        login: Login::new(cli.login_type).await?,
    });

    let dioxus = dioxus::server::router(App)
        .route("/api/heartbeat", get(get_heartbeat))
        .layer(Extension(server_state));

    Ok(dioxus)
}

async fn open_db(current_dir: &PathBuf) -> Result<toasty::Db, PVCSError> {
    if common::db_path(current_dir).try_exists()? {
        return common::open_db(current_dir).await;
    }

    tracing::info!("Initializing new database");
    let mut db = common::create_db(current_dir).await?;
    let now = jiff::Timestamp::now();

    toasty::create!(Repository {
        repository_id: RepositoryId::default(),
        name: "Repository",
        commit_count: 0,
        blob_size: BlobSize { min: 1024, average: 512 * 1024, max: 10 * 1024 * 1024 },
        last_updated_time: now,
    }).exec(&mut db).await?;

    toasty::create!(Branch {
        branch_id: BranchId::new(&now),
        name: "main",
        creation_time: now,
        user_id: UserId::default(),
    }).exec(&mut db).await?;

    Ok(db)
}

async fn build_blob_storage(cli: &Cli) -> Result<BlobStorage, PVCSError> {
    let (Some(endpoint), Some(bucket_name), Some(access_key_id), Some(secret_access_key)) = (&cli.s3_endpoint, &cli.s3_bucket_name, &cli.s3_access_key_id, &cli.s3_secret_access_key) else {
        tracing::info!("Blob Storage: Disk");
        tracing::info!("  Dir: {:?}", blobs_dir(&std::env::current_dir()?));
        return Ok(BlobStorage::Local);
    };

    let s3 = AmazonS3Builder::new()
        .with_endpoint(endpoint)
        .with_bucket_name(bucket_name)
        .with_access_key_id(access_key_id)
        .with_secret_access_key(secret_access_key);
    let s3 = if let Some(s3_region) = &cli.s3_region {
        s3.with_region(s3_region)
    } else { s3 };

    let client = s3.build()?;

    tracing::info!("Blob Storage: S3");
    tracing::info!("  Endpoint: {}", endpoint);
    if let Some(s3_region) = &cli.s3_region {
        tracing::info!("  Region: {}", s3_region);
    }
    tracing::info!("  Bucket: {}", bucket_name);
    if let Some(s3_prefix) = &cli.s3_prefix {
        tracing::info!("  Prefix: {}", s3_prefix);
    }

    Ok(BlobStorage::S3 { client, prefix: cli.s3_prefix.clone()})
}
