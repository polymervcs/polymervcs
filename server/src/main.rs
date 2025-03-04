mod command;

mod routes;

use std::sync::Arc;

use clap::Parser;
use command::Cli;
use common::{db::{blobsize::BlobSize, branch::{Branch, BranchId}, datetime::DateTime, repository::{Repository, RepositoryId}, watchers::init_database_watchers}, pvcserror::PVCSError, workspace_blobs_dir, workspace_db_path, workspace_pvcs_dir, BLOBS_DIR, PVCSDB};
use native_db::Database;
use relative_path::RelativePathBuf;
use routes::{heartbeat::heartbeat_router, protected::protected_router, signin::signin_router};

#[derive(Clone)]
pub struct AppState {
    blobs_dir: RelativePathBuf,
    db: PVCSDB,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let command = Cli::parse();
    let current_dir = RelativePathBuf::from_path(std::env::current_dir().unwrap()).unwrap();
    let db_path = workspace_db_path(&current_dir);
    
    let db = init_database(&db_path);
    init_database_watchers(db.clone())?;

    let state = AppState {
        blobs_dir: workspace_blobs_dir(&current_dir), 
        db: db.clone() 
    };

    let app = protected_router(state.clone())
        .merge(heartbeat_router())
        .merge(signin_router(state.clone()));

    let url = format!("0.0.0.0:{}", command.port.to_string());
    println!("Polymer VCS Server ({})", &url.to_string());    
    let listener = tokio::net::TcpListener::bind(url).await.unwrap();
    axum::serve(listener, app.into_make_service()).await?;

    Ok(())
}

fn init_database(db_path: &RelativePathBuf) -> PVCSDB {
    PVCSDB { db: Arc::new(open_db(&db_path).unwrap()) }
}

fn open_db<'a>(db_path: &RelativePathBuf) -> Result<Database<'a>, PVCSError> {
    if let Ok(db) = common::open_db(db_path) {
        return Ok(db)
    };

    let Some(parent) = db_path.parent() else {
        return Err(PVCSError::IOError(std::io::Error::new(std::io::ErrorKind::PermissionDenied, format!("Cannot create directory at {:?}", &db_path))));
    };

    println!("Initializing database");
    std::fs::create_dir_all(parent.to_path(""))?;    
    let db = common::create_db(db_path)?;
    let now = DateTime(chrono::Utc::now());
    let rw = db.rw_transaction()?;
    rw.insert(Repository {
        repository_id: RepositoryId::default(),
        name: "Repository".to_owned(),
        creation_time: now.clone(),
        blob_size: BlobSize { min: 128, average: 512, max: 2048 },
        last_updated_time: now.clone(),
    })?;
    rw.insert(Branch {
        branch_id: BranchId::new(&now),
        name: "main".to_owned(),
        creation_time: now,
    })?;
    rw.commit()?;
    
    Ok(db)
}