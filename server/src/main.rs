mod command;

mod routes;

use std::path::PathBuf;

use clap::Parser;
use command::Cli;
use common::{PVCS_ROOT_DIR, blobs_dir, current_dir, db::{blobsize::BlobSize, branch::{Branch, BranchId}, datetime::DateTime, repository::{Repository, RepositoryId}, user::UserId}, pvcserror::PVCSError};
use object_store::{ObjectStoreExt, aws::{AmazonS3, AmazonS3Builder}, signer::Signer};
use routes::{heartbeat::heartbeat_router, protected::protected_router, signin::signin_router};
use tokio::signal;

#[derive(Clone)]
pub enum BlobStorage {
    Local,
    S3 {
        client: AmazonS3,
        prefix: Option<String>,
    },
}

#[derive(Clone)]
pub struct AppState {
    current_dir: PathBuf,
    db: toasty::Db,
    blob_storage: BlobStorage,
}

#[tokio::main()]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("Starting Polymer VCS Server");
    tracing_subscriber::fmt::init();

    let cli = Cli::parse();
    let current_dir = current_dir().unwrap();

    let db = open_db(&current_dir).await?;

    let state = AppState {
        current_dir,
        db,
        blob_storage: build_blob_storage(&cli).await?,
    };

    let app = protected_router(state.clone())
        .merge(heartbeat_router())
        .merge(signin_router(state.clone()));

    let url = format!("0.0.0.0:{}", cli.port.to_string());
    println!("Running Polymer VCS Server ({})", &url.to_string());
    let listener = tokio::net::TcpListener::bind(url).await.unwrap();

    axum::serve(listener, app.into_make_service())
        .with_graceful_shutdown(shutdown_signal())
        .await?;

    Ok(())
}

async fn open_db(current_dir: &PathBuf) -> Result<toasty::Db, PVCSError> {
    if common::db_path(current_dir).try_exists()? {
        return common::open_db(current_dir).await;
    }

    println!("Initializing database");
    let mut db = common::create_db(current_dir).await?;
    let now = DateTime(jiff::Timestamp::now());

    toasty::create!(Repository {
        repository_id: RepositoryId::default(),
        name: "Repository",
        commit_count: 0,
        blob_size: BlobSize { min: 1024, average: 512 * 1024, max: 10 * 1024 * 1024 },
        last_updated_time: now.clone(),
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
        println!("Blob Storage: Disk");
        println!("  Dir: {:?}", blobs_dir(&std::env::current_dir()?));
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

    println!("Blob Storage: S3");
    println!("  Endpoint: {}", endpoint);
    if let Some(s3_region) = &cli.s3_region {
        println!("  Region: {}", s3_region);
    }
    println!("  Bucket: {}", bucket_name);
    if let Some(s3_prefix) = &cli.s3_prefix {
        println!("  Prefix: {}", s3_prefix);
    }

    Ok(BlobStorage::S3 { client, prefix: cli.s3_prefix.clone()})
}

async fn shutdown_signal() {
    let ctrl_c = async {
        signal::ctrl_c()
            .await
            .expect("failed to install Ctrl+C handler");
    };

    #[cfg(unix)]
    let terminate = async {
        signal::unix::signal(signal::unix::SignalKind::terminate())
            .expect("failed to install signal handler")
            .recv()
            .await;
    };

    #[cfg(not(unix))]
    let terminate = std::future::pending::<()>();

    tokio::select! {
        _ = ctrl_c => {},
        _ = terminate => {},
    }
}
