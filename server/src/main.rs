mod command;
mod error;

mod auth;
mod routes;

use std::{path::PathBuf, sync::Arc};

use auth::{open_auth, AuthInner, AuthWrapper};
use axum_login::{login_required, tower_sessions::MemoryStore, AuthManagerLayerBuilder};
use clap::Parser;
use command::Cli;
use common::{db::{watchers::init_database_watchers, wrapper::{DatabaseInner, DatabaseWrapper}}, open_db, AUTH_DB_PATH, BLOBS_DIR, DB_PATH, ROOT_DIR};
use once_cell::sync::OnceCell;
use routes::{login::login_router, logout::logout_router, protected::protected_router, register::register_router};
use tower_sessions::{cookie::Key, Expiry, SessionManagerLayer};

#[derive(Clone)]
struct AppState {
    auth: AuthWrapper,
    db: DatabaseWrapper,
}

static AUTH: OnceCell<AuthInner> = OnceCell::new();
static DATABASE: OnceCell<DatabaseInner> = OnceCell::new();

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let command = Cli::parse();

    let root_path = std::env::current_dir().unwrap().join(ROOT_DIR);
    let auth_path = root_path.join(AUTH_DB_PATH);
    let db_path = root_path.join(DB_PATH);
    let blob_path = std::env::current_dir()?.join(BLOBS_DIR);
    
    let (auth, db) = init_databases(&auth_path, &db_path);
    init_database_watchers(db.clone())?;

    let state = AppState { auth: auth.clone(), db: db.clone() };
    
    let session_store = MemoryStore::default();
    //FIXME: delete expired tokens

    let session_layer = SessionManagerLayer::new(session_store)
        .with_secure(false)
        // FIXME: delete expired tokens
        .with_expiry(Expiry::OnInactivity(time::Duration::days(1)))
        .with_signed(Key::generate());

    let auth_layer = AuthManagerLayerBuilder::new(
        auth::backend::Backend::new(auth.clone(), db.clone(), blob_path.clone()),
        session_layer
    ).build();

    let app = protected_router()
        .route_layer(login_required!(auth::backend::Backend, login_url = "/login"))
        .merge(login_router())
        .merge(logout_router())
        .merge(register_router(state.clone()))
        .layer(auth_layer);

    let url = format!("127.0.0.1:{}", command.port.to_string());
    println!("Polymer VCS Server (127.0.0.1:{})", command.port.to_string());
    let listener = tokio::net::TcpListener::bind(url).await.unwrap();
    axum::serve(listener, app.into_make_service()).await?;

    Ok(())
}

fn init_databases(auth_path: &PathBuf, db_path: &PathBuf) -> (AuthWrapper, DatabaseWrapper) {
    let auth = open_auth(&auth_path).unwrap();
    let db = open_db(&db_path).unwrap();
    
    let _ = AUTH.set(AuthInner(auth));    
    let _ = DATABASE.set(DatabaseInner(db));
   
    let auth = Arc::new(AUTH.get().expect("Auth Database error"));
    let db = Arc::new(DATABASE.get().expect("Database error"));

    (auth, db)
}

