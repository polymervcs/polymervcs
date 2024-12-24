mod command;

mod routes;

use std::{path::PathBuf, sync::Arc};

use clap::Parser;
use command::Cli;
use common::{db::{watchers::init_database_watchers, wrapper::{DatabaseInner, DatabaseWrapper}}, open_db, BLOBS_DIR, DATABASE_DIR, DB_PATH, PVCS_ROOT_DIR};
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