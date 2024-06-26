mod error;

mod op;
mod auth_db; 

use std::{convert::Infallible, sync::Arc};

use auth_db::AUTH_MODELS;
use common::db::{op::open::open, MODELS};
use native_db::Database;
use once_cell::sync::OnceCell;
use op::{auth::with_auth, create_workspace::create_workspace, login::login, register::register, session::expire::expire_previous};
use warp::Filter;

struct AuthInner(Database<'static>);
struct DBInner(Database<'static>);

type Auth = Arc<&'static AuthInner>;
type DB = Arc<&'static DBInner>;

static AUTH: OnceCell<AuthInner> = OnceCell::new();
static DATABASE: OnceCell<DBInner> = OnceCell::new();

#[tokio::main]
async fn main() {
    let db_path = std::env::current_dir().unwrap().join("vc.db");
    let db = open(&db_path, &MODELS).unwrap();
    let _ = DATABASE.set(DBInner(db));
    let db = Arc::new(DATABASE.get().expect("Database error"));

    let auth_path = std::env::current_dir().unwrap().join("vcauth.db");
    let auth = open(&auth_path, &AUTH_MODELS).unwrap();
    let _ = AUTH.set(AuthInner(auth));
    let auth = Arc::new(AUTH.get().expect("Database error"));

    expire_previous(auth.clone()).unwrap();

    let login = warp::path!("login")
        .and(warp::post())
        .and(warp::body::content_length_limit(1024 * 16).and(warp::body::json()))
        .and(with_auth_db(auth.clone()))
        .and(with_db(db.clone()))
        .and_then(login);

    let regiser = warp::path!("register")
        .and(warp::post())
        .and(warp::body::content_length_limit(1024 * 16).and(warp::body::json()))
        .and(with_auth_db(auth.clone()))
        .and(with_db(db.clone()))
        .and_then(register);

    let create_workspace = warp::path!("createworkspace")
        .and(warp::post())
        .and(with_auth(auth.clone()))
        .and(with_db(db.clone()))
        .and_then(create_workspace);

    let routes = login
        .or(regiser)
        .or(create_workspace);

    warp::serve(routes).run(([127, 0, 0, 1], 3030)).await;
}

fn with_auth_db(auth: Auth,) -> impl Filter<Extract = (Auth,), Error = Infallible> + Clone {
    warp::any().map(move || auth.clone())
}

fn with_db(db: DB,) -> impl Filter<Extract = (DB,), Error = Infallible> + Clone {
    warp::any().map(move || db.clone())
}
