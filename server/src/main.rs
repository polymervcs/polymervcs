mod error;

mod routes;
mod auth;

use std::sync::Arc;

use auth::AUTH_MODELS;
use axum::{routing::get, Router};
use axum_login::{login_required, tower_sessions::MemoryStore, AuthManagerLayerBuilder};
use common::db::{op::open::open, MODELS};
use once_cell::sync::OnceCell;
use routes::protected::createworkspace::create_workspace;
use tower_sessions::{cookie::Key, SessionManagerLayer};

struct AuthInner(native_db::Database<'static>);
struct DatabaseInner(native_db::Database<'static>);

type Auth = Arc<&'static AuthInner>;
type Database = Arc<&'static DatabaseInner>;

#[derive(Clone)]
struct AppState {
    auth: Auth,
    db: Database,
}

static AUTH: OnceCell<AuthInner> = OnceCell::new();
static DATABASE: OnceCell<DatabaseInner> = OnceCell::new();

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let (auth, db) = init_databases();
    let state = AppState{ auth: auth.clone(), db: db.clone() };

    let session_store = MemoryStore::default();
    // TODO: delete expired tokens

     let session_layer = SessionManagerLayer::new(session_store)
         .with_secure(false)
         // TODO: delete expired tokens
         .with_signed(Key::generate());

    let auth_layer = AuthManagerLayerBuilder::new(
        auth::backend::Backend::new(auth.clone(), db.clone()),
        session_layer
    ).build();

    let server = Router::new()
        .route("/createworkspace", get(create_workspace))
        .with_state(state)
        .route_layer(login_required!(auth::backend::Backend, login_url = "/login"))
        .layer(auth_layer);

    let listener = tokio::net::TcpListener::bind("0.0.0.0:3000").await.unwrap();
    axum::serve(listener, server.into_make_service()).await?;

    Ok(())
}

fn init_databases() -> (Auth, Database) {
    let auth_path = std::env::current_dir().unwrap().join("vcauth.db");
    let auth = open(&auth_path, &AUTH_MODELS).unwrap();
    let _ = AUTH.set(AuthInner(auth));
    
    let db_path = std::env::current_dir().unwrap().join("vc.db");
    let db = open(&db_path, &MODELS).unwrap();
    let _ = DATABASE.set(DatabaseInner(db));
    
    let auth = Arc::new(AUTH.get().expect("Database error"));
    let db = Arc::new(DATABASE.get().expect("Database error"));

    (auth, db)
}
