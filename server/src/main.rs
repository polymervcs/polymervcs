mod command;

mod routes;

use std::{path::PathBuf, sync::Arc};

use clap::Parser;
use command::Cli;
use common::{current_dir, db::{blobsize::BlobSize, branch::{Branch, BranchId}, datetime::DateTime, repository::{Repository, RepositoryId}, watchers::init_database_watchers}, db_path, pvcserror::PVCSError, PVCSDB};
use native_db::Database;
use routes::{heartbeat::heartbeat_router, protected::protected_router, signin::signin_router};

#[derive(Clone)]
pub struct AppState {
    current_dir: PathBuf,
    db: PVCSDB,
}

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let command = Cli::parse();
    let current_dir = current_dir().unwrap();
    
    let db = init_database(&current_dir);
    init_database_watchers(db.clone())?;

    let state = AppState {
        current_dir, 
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

fn init_database(current_dir: &PathBuf) -> PVCSDB {
    PVCSDB { db: Arc::new(open_db(current_dir).unwrap()) }
}

fn open_db<'a>(current_dir: &PathBuf) -> Result<Database<'a>, PVCSError> {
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