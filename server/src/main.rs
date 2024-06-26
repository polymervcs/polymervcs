mod error;
mod op;

use std::{convert::Infallible, sync::Arc};

use common::db::op::open::open;
use native_db::Database;
use once_cell::sync::OnceCell;
use op::{auth::with_auth, create_workspace::create_workspace, login::login, register::register, session::expire::expire_previous};
use warp::Filter;

pub type DB = Arc<&'static Database<'static>>;

static DATABASE: OnceCell<Database<'static>> = OnceCell::new();

#[tokio::main]
async fn main() {
    let db_path = std::env::current_dir().unwrap().join("vc.db");
    let db = open(&db_path).unwrap();
    let _ = DATABASE.set(db);
    let db = Arc::new(DATABASE.get().expect("Database error"));

    expire_previous(db.clone()).unwrap();

    let login = warp::path!("login")
        .and(warp::post())
        .and(with_db(db.clone()))
        .and(warp::body::content_length_limit(1024 * 16).and(warp::body::json()))
        .and_then(login);

    let regiser = warp::path!("register")
        .and(warp::post())
        .and(with_db(db.clone()))
        .and(warp::body::content_length_limit(1024 * 16).and(warp::body::json()))
        .and_then(register);

    let create_workspace = warp::path!("createworkspace")
        .and(with_auth(db.clone()))
        .and_then(create_workspace);

    let routes = login
        .or(regiser)
        .or(create_workspace)
        .recover(error::handle_rejection);

    warp::serve(routes).run(([127, 0, 0, 1], 3030)).await;
}

fn with_db(db: DB) -> impl Filter<Extract = (DB,), Error = Infallible> + Clone {
    warp::any().map(move || db.clone())
}
