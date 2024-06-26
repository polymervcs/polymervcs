use std::sync::Arc;

use common::db::session::Session;
use native_db::Database;
use serde::{Deserialize, Serialize};
use warp::{reject::{self, Rejection}, reply::{self, Reply}};

use crate::error::Error;

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct LoginArgs {
    pub user: String,
    pub password: String,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct LoginResponse {
    pub session: Session
}

pub async fn login(db: Arc<Database<'static>>, login_args: LoginArgs) -> Result<impl Reply, Rejection> {
    match common::db::op::loginuser::login_user(&db, login_args.user, login_args.password) {
        Ok(user_session) => {
            Ok(reply::json(&LoginResponse { session: user_session.session }))
        },
        Err(_) => Err(reject::custom(Error::WrongCredentialsError))
    }
}