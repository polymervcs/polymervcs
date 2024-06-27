use argon2::{Argon2, PasswordHash, PasswordVerifier};
use axum::{debug_handler, extract::{self, State}, http::StatusCode, Extension, Json};
use axum_extra::TypedHeader;
use common::db::user::User;
use headers::{Header, Connection};
use serde::{Deserialize, Serialize};

use crate::{auth_db::userpasswords::UserPassword, error::Error, AppState, Auth};

use super::session::{expire::expire_new, generate::generate};

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct LoginArgs {
    pub email: String,
    pub password: String,
}

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct LoginResponse {
    pub session_key: u128
}

#[debug_handler]
pub async fn login(Extension(state): Extension<AppState>, login_args: Json<LoginArgs>) -> Result<Json<LoginResponse>, Error> {
    let (auth, db) = (state.auth, state.db);
    let (email, password) = (&login_args.email.clone(), &login_args.password.clone());

    let Some(user) = User::get(&db.0, email) else {
        return Err(Error::WrongCredentialsError)
    };
    
    let Some(user_password) = &db.0.r_transaction()?.get().primary::<UserPassword>(user.user_id)? else {
        return Err(Error::WrongCredentialsError)
    };

    let parsed_hash = match PasswordHash::new(&user_password.hashed_password) {
        Ok(parsed_hash) => parsed_hash,
        Err(_) => return Err(Error::WrongCredentialsError)
    };

    match Argon2::default().verify_password(password.as_bytes(), &parsed_hash) {
        Ok(_) => (),
        Err(_) => return Err(Error::WrongCredentialsError)
    };

    let user_session = generate(&user);
    expire_new(auth.clone(), user_session.clone());

    let rw = auth.0.rw_transaction()?;
    rw.insert(user_session.clone())?;
    rw.commit()?;

    Ok(Json(LoginResponse{ session_key: user_session.key }))
}
