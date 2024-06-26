mod error;
mod op;

use std::{convert::Infallible, sync::Arc};

use common::db::op::open::open;
use native_db::Database;
use op::{login::login, register::register};
use warp::Filter;
use lazy_static::lazy_static;

lazy_static! {
    static ref DATABASE: Arc<Database<'static>> = {
        let db_path = std::env::current_dir().unwrap().join("vc.db");
        Arc::new(open(&db_path).unwrap())
    };
}

#[tokio::main]
async fn main() {
    let login = warp::path!("login")
        .and(warp::post())
        .and(with_db(DATABASE.clone()))
        .and(warp::body::content_length_limit(1024 * 16).and(warp::body::json()))
        .and_then(login);

    let regiser = warp::path!("register")
        .and(warp::post())
        .and(with_db(DATABASE.clone()))
        .and(warp::body::content_length_limit(1024 * 16).and(warp::body::json()))
        .and_then(register);

    let routes = login
        .or(regiser)
        .recover(error::handle_rejection);

    warp::serve(routes).run(([127, 0, 0, 1], 3030)).await;
}

fn with_db(db: Arc<Database<'static>>) -> impl Filter<Extract = (Arc<Database<'static>>,), Error = Infallible> + Clone {
    warp::any().map(move || db.clone())
}
