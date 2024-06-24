use std::convert::Infallible;

use common::db::op::open::open;
use native_db::DatabaseBuilder;
use serde::{Deserialize, Serialize};
use warp::{Filter, http::StatusCode};

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct RegisterArgs {
    pub user: String,
    pub password: String,
}

pub fn server_register<'a>() -> impl Filter<Extract = (impl warp::Reply,), Error = warp::Rejection> + Clone + 'a  {
    warp::path!("todos")
        .and(warp::post())
        .and(json_body())
        .and_then(register_user)
}

fn json_body() -> impl Filter<Extract = (RegisterArgs,), Error = warp::Rejection> + Clone {
    // When accepting a body, we want a JSON body
    // (and to reject huge payloads)...
    warp::body::content_length_limit(1024 * 16).and(warp::body::json())
}

async fn register_user(register_args: RegisterArgs) -> Result<impl warp::Reply, Infallible> {
    let db_path = std::env::current_dir().unwrap().join("vc.db");
    let mut builder = DatabaseBuilder::new();
    let db = open(&db_path, &mut builder).unwrap();    
    
    let res = match common::db::op::registeruser::register_user(&db, register_args.user, register_args.password) {
        Ok(_) => StatusCode::CREATED,
        Err(_) => StatusCode::BAD_REQUEST,
    };

    Ok(res)
}
