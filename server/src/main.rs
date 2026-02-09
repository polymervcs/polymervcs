mod command;

mod routes;

use std::{path::PathBuf, sync::Arc};

use clap::Parser;
use command::Cli;
use common::{PVCS_ROOT_DIR, blobs_dir, current_dir, db::{blobsize::BlobSize, branch::{Branch, BranchId}, datetime::DateTime, repository::{Repository, RepositoryId}, user::UserId, watchers::init_database_watchers}, pvcserror::PVCSError};
use native_db::Database;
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
    db: Arc<Database<'static>>,
    blob_storage: BlobStorage,
}

#[tokio::main()]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    println!("Starting Polymer VCS Server");    
    
    let cli = Cli::parse();
    let current_dir = current_dir().unwrap();
    
    let db = Arc::new(open_db(&current_dir).await?);
    init_database_watchers(db.clone())?;
    
    let state = AppState {
        current_dir, 
        db: db.clone(),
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

async fn open_db<'a>(current_dir: &PathBuf) -> Result<Database<'a>, PVCSError> {
    if let Ok(db) = common::open_db(current_dir) {
        return Ok(db)
    };

    println!("Initializing database");
    let db = common::create_db(current_dir)?;
    let now = DateTime(chrono::Utc::now());
    let rw = db.rw_transaction()?;
    rw.insert(Repository {
        repository_id: RepositoryId::default(),
        name: "Repository".to_owned(),
        commit_count: 0,
        blob_size: BlobSize { min: 1024, average: 512 * 1024, max: 10 * 1024 * 1024 },
        last_updated_time: now.clone(),
    })?;
    rw.insert(Branch {
        branch_id: BranchId::new(&now),
        name: "main".to_owned(),
        creation_time: now,
        user_id: UserId::default(),
    })?;
    rw.commit()?;
    
    Ok(db)
}

async fn build_blob_storage(cli: &Cli) -> Result<BlobStorage, PVCSError> {    
    let (Some(endpoint), Some(bucket_name), Some(access_key_id), Some(secret_access_key)) = (&cli.s3_endpoint, &cli.s3_bucket_name, &cli.s3_access_key_id, &cli.s3_secret_access_key) else {
        println!("Blob Storage: Local: {:?}", blobs_dir(&std::env::current_dir()?));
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