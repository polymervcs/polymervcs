mod error;

mod routes;
mod auth_db;

use std::sync::Arc;

use auth_db::AUTH_MODELS;
use axum::{routing::post, Router};
use common::db::{op::open::open, MODELS};
use once_cell::sync::OnceCell;
use routes::{login::login, register::register, session::expire::expire_previous};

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
static STATE: OnceCell<AppState> = OnceCell::new();

#[tokio::main]
async fn main() -> Result<(), Box<dyn std::error::Error>> {
    let db_path = std::env::current_dir().unwrap().join("vc.db");
    let db = open(&db_path, &MODELS).unwrap();
    let _ = DATABASE.set(DatabaseInner(db));
    
    let auth_path = std::env::current_dir().unwrap().join("vcauth.db");
    let auth = open(&auth_path, &AUTH_MODELS).unwrap();
    let _ = AUTH.set(AuthInner(auth));
    
    let db = Arc::new(DATABASE.get().expect("Database error"));
    let auth = Arc::new(AUTH.get().expect("Database error"));

    let _ = STATE.set(AppState{ auth: auth.clone(), db: db.clone() });

    expire_previous(auth).unwrap();

    let login = Router::new()
        .route("/login", post(login))
        .route("/register", post(register))
        .with_state(STATE.clone());

    let listener = tokio::net::TcpListener::bind("0.0.0.0:3000").await.unwrap();
    axum::serve(listener, login).await?;

    Ok(())
}
