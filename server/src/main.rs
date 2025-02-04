mod command;

mod routes;

use std::{path::PathBuf, sync::Arc};

use clap::Parser;
use command::Cli;
use common::{db::{blobsize::BlobSize, branch::{Branch, BranchId}, datetime::DateTime, repository::{Repository, RepositoryId}, watchers::init_database_watchers, wrapper::{DatabaseInner, DatabaseWrapper}, MODELS}, pvcserror::PVCSError, BLOBS_DIR, DATABASE_DIR, DB_PATH, PVCS_ROOT_DIR};
use native_db::{Builder, Database};
use once_cell::sync::OnceCell;
use routes::{heartbeat::heartbeat_router, protected::protected_router, signin::signin_router};

#[derive(Clone)]
pub struct AppState {
    blobs_path: PathBuf,
    db: DatabaseWrapper,
}

static DATABASE: OnceCell<DatabaseInner> = OnceCell::new();

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let command = Cli::parse();

    let root_path = std::env::current_dir().unwrap().join(PVCS_ROOT_DIR);
    let db_path = root_path.join(DATABASE_DIR).join(DB_PATH);
    
    let db = init_database(&db_path);
    init_database_watchers(db.clone())?;

    let state = AppState { blobs_path: root_path.join(BLOBS_DIR), db: db.clone() };

    let app = protected_router(state.clone())
        .merge(heartbeat_router())
        .merge(signin_router(state.clone()));

    let url = format!("0.0.0.0:{}", command.port.to_string());
    println!("Polymer VCS Server ({})", &url.to_string());    
    let listener = tokio::net::TcpListener::bind(url).await.unwrap();
    axum::serve(listener, app.into_make_service()).await?;

    Ok(())
}

fn init_database(db_path: &PathBuf) -> DatabaseWrapper {
    let db = open_db(&db_path).unwrap();
    let _ = DATABASE.set(DatabaseInner(db));
    Arc::new(DATABASE.get().expect("Database error"))
}

fn open_db<'a>(db_path: &PathBuf) -> Result<Database<'a>, PVCSError> {
    let builder = Builder::new();
    if let Ok(db) = builder.open(&MODELS, db_path) {
        return Ok(db)
    };

    let Some(parent) = db_path.parent() else {
        return Err(PVCSError::IOError(std::io::Error::new(std::io::ErrorKind::PermissionDenied, format!("Cannot create directory at {:?}", &db_path))));
    };

    println!("Initializing database");
    std::fs::create_dir_all(parent)?;    
    let db = match builder.create(&MODELS, db_path) {
        Ok(db) => db,
        Err(err) => return Err(PVCSError::DBError(err)),
    };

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
    
    Ok(builder.open(&MODELS, db_path)?)
}