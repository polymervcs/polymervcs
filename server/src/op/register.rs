use std::{convert::Infallible, sync::Arc};

use native_db::Database;
use serde::{Deserialize, Serialize};
use warp::http::StatusCode;

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct RegisterArgs {
    pub user: String,
    pub password: String,
}

pub async fn register(db: Arc<Database<'static>>, register_args: RegisterArgs) -> Result<impl warp::Reply, Infallible> {    
    let res = match common::db::op::registeruser::register_user(&db, register_args.user, register_args.password) {
        Ok(_) => StatusCode::CREATED,
        Err(_) => StatusCode::BAD_REQUEST,
    };

    Ok(res)
}
