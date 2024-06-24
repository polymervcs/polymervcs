mod error;
mod op;

use std::{collections::HashSet, convert::Infallible, sync::{Arc, RwLock}};

use bytes::{Bytes, BytesMut};
use op::{login::login, register::register};
use rand::{self, RngCore};
use warp::Filter;

type ActiveTokens = Arc<RwLock<HashSet<String>>>;

#[tokio::main]
async fn main() {
    let mut jwt_secret = BytesMut::with_capacity(256);
    rand::thread_rng().fill_bytes(&mut jwt_secret);
    let jwt_secret = jwt_secret.freeze();

    let active_tokens = Arc::new(RwLock::new(HashSet::<String>::new()));

    let login = warp::path!("login")
        .and(warp::post())
        .and(with_jwt_secret(jwt_secret.clone()))
        .and(with_active_tokens(active_tokens.clone()))
        .and(warp::body::content_length_limit(1024 * 16).and(warp::body::json()))
        .and_then(login);

    let regiser = warp::path!("register")
        .and(warp::post())
        .and(warp::body::content_length_limit(1024 * 16).and(warp::body::json()))
        .and_then(register);

    let routes = login
        .or(regiser)
        .recover(error::handle_rejection);

    warp::serve(routes).run(([127, 0, 0, 1], 3030)).await;
}

fn with_jwt_secret(jwt_secret: Bytes) -> impl Filter<Extract = (Bytes,), Error = Infallible> + Clone {
    warp::any().map(move || jwt_secret.clone())
}

fn with_active_tokens(active_tokens: ActiveTokens) -> impl Filter<Extract = (ActiveTokens,), Error = Infallible> + Clone {
    warp::any().map(move || active_tokens.clone())
}
