use std::convert::Infallible;

use argon2::{password_hash::{rand_core::OsRng, PasswordHasher, SaltString}, Argon2 };
use chrono::Utc;
use common::db::user::{User, UserId};
use serde::{Deserialize, Serialize};
use warp::http::StatusCode;

use crate::{error::Error, DB};

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct RegisterArgs {
    pub user: String,
    pub password: String,
}

pub async fn register(db: DB, register_args: RegisterArgs) -> Result<impl warp::Reply, Infallible> {    
    match register_user_impl(db.clone(), register_args.user, register_args.password) {
        Ok(_) => Ok(StatusCode::CREATED),
        Err(_) => Ok(StatusCode::BAD_REQUEST),
    }
}

fn register_user_impl(db: DB, email: String, password: String) -> Result<(), Error> {
    if let Some(_) = User::get(db.clone(), &email) {
        return Err(Error::UserAlreadyExistsError);
    }

    let now = Utc::now();
    let rw = db.rw_transaction()?;
    rw.insert(User {
        user_id: UserId::new(now),
        creation_time: now,
        email,
        hashed_password: hash(password.as_bytes()),
    })?;
    rw.commit()?;

    Ok(())
}

pub fn hash(password: &[u8]) -> String {
    let salt = SaltString::generate(&mut OsRng);
    Argon2::default().hash_password(password, &salt).unwrap().to_string()
}
