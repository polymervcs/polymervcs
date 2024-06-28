
use argon2::{password_hash::{rand_core::OsRng, PasswordHasher, SaltString}, Argon2 };
use axum::{debug_handler, routing::post, Extension, Json, Router};
use chrono::Utc;
use common::db::user::{User, UserId};
use serde::{Deserialize, Serialize};

use crate::{auth::userpasswords::UserPassword, error::Error, AppState};

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct RegisterArgs {
    pub email: String,
    pub password: String,
}

pub fn register_router(state: AppState) -> Router<()> {
    Router::new()
        .route("/register", post(post_register))
        .with_state(state)
}

#[debug_handler]
async fn post_register(Extension(state): Extension<AppState>, register_args: Json<RegisterArgs>) -> Result<(), Error> {
    let (auth, db) = (state.auth, state.db);
    let (email, password) = (&register_args.email, &register_args.password);
    
    if let Some(_) = User::get(&db.0, &register_args.email) {
        return Err(Error::UserAlreadyExistsError);
    }

    let now = Utc::now();
    let user_id = UserId::new(now);
    let rw = db.0.rw_transaction()?;
    rw.insert(User {
        user_id,
        creation_time: now,
        email: email.clone(),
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