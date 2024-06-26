use argon2::{Argon2, PasswordHash, PasswordVerifier};
use common::db::{onetomany::usersessions::UserSessions, session::Session, user::User};
use serde::{Deserialize, Serialize};
use warp::{reject::{self, Rejection}, reply::{self, Reply}};

use crate::{error::Error, DB};

use super::session::{generate::generate, expire::expire_new};

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct LoginArgs {
    pub email: String,
    pub password: String,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct LoginResponse {
    pub session: Session
}

pub async fn login(db: DB, login_args: LoginArgs) -> Result<impl Reply, Rejection> {
    match login_impl(db, login_args) {
        Ok(user_session) => {
            Ok(reply::json(&LoginResponse { session: user_session.session }))
        },
        Err(err) => Err(reject::custom(err))
    }
}

fn login_impl(db: DB, login_args: LoginArgs) -> Result<UserSessions, Error> {
    let user = User::get(db.clone(), &login_args.email);
    let user = match user {
        Some(user) => user,
        None => return Err(Error::WrongCredentialsError)
    };

    let parsed_hash = match PasswordHash::new(&user.hashed_password) {
        Ok(parsed_hash) => parsed_hash,
        Err(_) => return Err(Error::WrongCredentialsError)
    };

    match Argon2::default().verify_password(login_args.password.as_bytes(), &parsed_hash) {
        Ok(_) => (),
        Err(_) => return Err(Error::WrongCredentialsError)
    };

    let user_session = generate(&user);
    expire_new(db.clone(), user_session.clone());

    let rw = db.rw_transaction()?;
    rw.insert(user_session.clone())?;
    rw.commit()?;

    Ok(user_session)
}
