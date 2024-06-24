use bytes::Bytes;
use common::db::op::open::open;
use native_db::DatabaseBuilder;
use serde::{Deserialize, Serialize};
use warp::{reject::{self, Rejection}, reply::{self, Reply}};

use crate::{error::Error, ActiveTokens};

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct LoginArgs {
    pub user: String,
    pub password: String,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct LoginResponse {
    pub token: String
}

pub async fn login(jwt_secret: Bytes, active_tokens: ActiveTokens, login_args: LoginArgs) -> Result<impl Reply, Rejection> {
    let db_path = std::env::current_dir().unwrap().join("vc.db");
    let mut builder = DatabaseBuilder::new();
    let db = open(&db_path, &mut builder).unwrap();    

    match common::db::op::loginuser::login_user(&db, jwt_secret, login_args.user, login_args.password) {
        Ok(token) => {
            active_tokens.write().unwrap().insert(token.clone());

            Ok(reply::json(&LoginResponse { token }))
        },
        Err(_) => Err(reject::custom(Error::WrongCredentialsError))
    }
}