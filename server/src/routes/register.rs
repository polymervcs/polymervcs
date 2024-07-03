
use argon2::{password_hash::{rand_core::OsRng, PasswordHasher, SaltString}, Argon2 };
use axum::{debug_handler, extract::{Json, State}, http::StatusCode, routing::post, Router};
use chrono::Utc;
use common::{client::register::RegisterArgs, db::user::{User, UserId}};

use crate::{auth::userpasswords::UserPassword, error::Error, AppState};

pub fn register_router() -> Router<AppState> {
    Router::new().route("/register", post(post_register))
}

#[debug_handler]
async fn post_register(State(state): State<AppState>, Json(register_args): Json<RegisterArgs>) -> Result<StatusCode, Error> {
    let (auth, db) = (state.auth, state.db);
    
    if let Some(_) = User::get(&db.0, &register_args.email) {
        return Ok(StatusCode::CONFLICT);
    }

    let now = Utc::now();
    let user_id = UserId::new(now);
    let rw = db.0.rw_transaction()?;
    rw.insert(User {
        user_id,
        creation_time: now,
        email: register_args.email.clone(),
    })?;
    rw.commit()?;

    let rw = auth.0.rw_transaction()?;
    rw.insert(UserPassword {
        user_id,
        hashed_password: hash(register_args.password.as_bytes()),
    })?;
    rw.commit()?;

    Ok(StatusCode::CREATED)
}

pub fn hash(password: &[u8]) -> String {
    let salt = SaltString::generate(&mut OsRng);
    Argon2::default().hash_password(password, &salt).unwrap().to_string()
}