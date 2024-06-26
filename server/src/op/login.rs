use argon2::{Argon2, PasswordHash, PasswordVerifier};
use common::db::user::User;
use serde::{Deserialize, Serialize};
use warp::{reject::{self, Rejection}, reply::{self, Reply}};

use crate::{auth_db::{userpasswords::UserPassword, usersession::UserSession}, error::Error, Auth, DB};

use super::session::{generate::generate, expire::expire_new};

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct LoginArgs {
    pub email: String,
    pub password: String,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct LoginResponse {
    pub session_key: u128
}

pub async fn login(login_args: LoginArgs, auth: Auth, db: DB) -> Result<impl Reply, Rejection> {
    match login_impl(auth, db, login_args) {
        Ok(user_session) => {
            Ok(reply::json(&LoginResponse { session_key: user_session.key}))
        },
        Err(err) => Err(reject::custom(err))
    }
}

fn login_impl(auth: Auth, db: DB, login_args: LoginArgs) -> Result<UserSession, Error> {
    let Some(user) = User::get(&db.0, &login_args.email) else {
        return Err(Error::WrongCredentialsError)
    };
    
    let Some(user_password) = db.0.r_transaction()?.get().primary::<UserPassword>(user.user_id)? else {
        return Err(Error::WrongCredentialsError)
    };

    let parsed_hash = match PasswordHash::new(&user_password.hashed_password) {
        Ok(parsed_hash) => parsed_hash,
        Err(_) => return Err(Error::WrongCredentialsError)
    };

    match Argon2::default().verify_password(login_args.password.as_bytes(), &parsed_hash) {
        Ok(_) => (),
        Err(_) => return Err(Error::WrongCredentialsError)
    };

    let user_session = generate(&user);
    expire_new(auth.clone(), user_session.clone());

    let rw = auth.0.rw_transaction()?;
    rw.insert(user_session.clone())?;
    rw.commit()?;

    Ok(user_session)
}
