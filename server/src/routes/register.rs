
use argon2::{password_hash::{rand_core::OsRng, PasswordHasher, SaltString}, Argon2 };
use axum::{debug_handler, extract::{Json, State}, http::StatusCode, response::IntoResponse, routing::post, Router};
use chrono::Utc;
use common::{client::register::RegisterArgs, db::user::{User, UserId}, pvcserror::PVCSError};

use crate::{auth::userpasswords::UserPassword, AppState};

pub fn register_router(state: AppState) -> Router<()> {
    Router::new().route("/register", post(post_register)).with_state(state)
}

#[debug_handler]
async fn post_register(State(state): State<AppState>, Json(register_args): Json<RegisterArgs>) -> Result<impl IntoResponse, PVCSError> {
    let (auth, db) = (state.auth, state.db);
    
    if let Some(_) = User::get(&db.0, &register_args.email)? {
        return Err(PVCSError::UserAlreadyExistsError);
    }

    let now = Utc::now();
    let user_id = UserId::new(now);
    
    let db_rw = db.0.rw_transaction().unwrap();
    let auth_rw = auth.0.rw_transaction()?;
    
    db_rw.insert(User {
        user_id,
        creation_time: now,
        email: register_args.email.clone(),
    })?;
    
    auth_rw.insert(UserPassword {
        user_id,
        hashed_password: hash(register_args.password.as_bytes()),
    })?;
    
    db_rw.commit()?;
    auth_rw.commit()?;

    Ok(StatusCode::CREATED)
}

pub fn hash(password: &[u8]) -> String {
    let salt = SaltString::generate(&mut OsRng);
    Argon2::default().hash_password(password, &salt).unwrap().to_string()
}