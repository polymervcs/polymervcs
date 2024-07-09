mod error;

mod routes;
mod auth;

use std::{path::PathBuf, sync::Arc, time::Duration};

use auth::AUTH_MODELS;
use axum_login::{login_required, tower_sessions::MemoryStore, AuthManagerLayerBuilder};
use common::{db::{self, branch::Branch, commit::Commit, committedfile::CommittedFile, lock::Lock, manytomany::ancestries::Ancestries, onetomany::{branchbranches::BranchBranches, branchcommits::BranchCommits, repositorybranches::RepositoryBranches, repositorylocks::RepositoryLocks}, repository::Repository, user::User, MODELS}, open, vcerror::VCError};
use notify::{event::{MetadataKind, ModifyKind}, EventKind, RecommendedWatcher, RecursiveMode, Watcher};
use once_cell::sync::OnceCell;
use routes::{login::login_router, logout::logout_router, protected::protected_router, register::register_router};
use tokio::{spawn, sync::mpsc, task::{spawn_blocking, spawn_local}};
use tower_sessions::{cookie::Key, Expiry, SessionManagerLayer};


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
    let auth_path = std::env::current_dir().unwrap().join("vcauth.db");
    let db_path = std::env::current_dir().unwrap().join("vc.db");

    let blob_path = std::env::current_dir()?.join("blobs");
    
    let (auth, db) = init_databases(&db_path, &auth_path);

    let state = AppState { auth: auth.clone(), db: db.clone() };
    
    let session_store = MemoryStore::default();
    //FIXME: delete expired tokens

    let session_layer = SessionManagerLayer::new(session_store)
        .with_secure(false)
        // FIXME: delete expired tokens
        .with_expiry(Expiry::OnInactivity(time::Duration::days(1)))
        .with_signed(Key::generate());

    let auth_layer = AuthManagerLayerBuilder::new(
        auth::backend::Backend::new(auth.clone(), db.clone(), db_path.clone(), blob_path.clone()),
        session_layer
    ).build();

    let app = protected_router()
        .route_layer(login_required!(auth::backend::Backend, login_url = "/login"))
        .merge(login_router())
        .merge(logout_router())
        .merge(register_router(state.clone()))
        .layer(auth_layer);

    let listener = tokio::net::TcpListener::bind("127.0.0.1:3000").await.unwrap();
    axum::serve(listener, app.into_make_service()).await?;

    Ok(())
}

fn init_databases(db_path: &PathBuf, auth_path: &PathBuf) -> (Auth, Database) {
    let auth = open(&auth_path, &AUTH_MODELS, auth::create_defaults).unwrap();
    let _ = AUTH.set(AuthInner(auth));
    
    let db = open(&db_path, &MODELS, db::createdefaults::create_defaults).unwrap();
    let _ = DATABASE.set(DatabaseInner(db));
    
    let auth = Arc::new(AUTH.get().expect("Database error"));
    let db = Arc::new(DATABASE.get().expect("Database error"));

    (auth, db)
}
