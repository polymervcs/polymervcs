use std::convert::Infallible;

use argon2::{password_hash::{rand_core::OsRng, PasswordHasher, SaltString}, Argon2 };
use chrono::Utc;
use common::db::user::{User, UserId};
use serde::{Deserialize, Serialize};
use warp::http::StatusCode;

use crate::{auth_db::userpasswords::UserPassword, error::Error, Auth, DB};

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct RegisterArgs {
    pub user: String,
    pub password: String,
}

pub async fn register(register_args: RegisterArgs, auth: Auth, db: DB) -> Result<impl warp::Reply, Infallible> {    
    match register_user_impl(auth.clone(), db.clone(), register_args.user, register_args.password) {
        Ok(_) => Ok(StatusCode::CREATED),
        Err(_) => Ok(StatusCode::BAD_REQUEST),
    }
}

fn register_user_impl(auth: Auth, db: DB, email: String, password: String) -> Result<(), Error> {
    if let Some(_) = User::get(&db.0, &email) {
        return Err(Error::UserAlreadyExistsError);
    }

    let now = Utc::now();
    let user_id = UserId::new(now);
    let rw = db.0.rw_transaction()?;
    rw.insert(User {
        user_id,
        creation_time: now,
        email,
    })?;
    rw.commit()?;

    let rw = auth.0.rw_transaction()?;
    rw.insert(UserPassword {
        user_id,
        hashed_password: hash(password.as_bytes()),
    })?;
    rw.commit()?;

    Ok(())
}

pub fn hash(password: &[u8]) -> String {
    let salt = SaltString::generate(&mut OsRng);
    Argon2::default().hash_password(password, &salt).unwrap().to_string()
}
