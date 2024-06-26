use argon2::{Argon2, PasswordHash, PasswordVerifier };
use bytes::Bytes;
use chrono::Utc;
use jsonwebtoken::{encode, Algorithm, EncodingKey, Header};
use native_db::Database;
use serde::{Deserialize, Serialize};

use crate::{db::{onetomany::usersessions::{UserSessions, UserSessionsId}, session::Session, user::{User, UserKey}}, vcerror::VCError};

#[derive(Debug, Deserialize, Serialize)]
struct Claims {
    sub: String,
    exp: usize,
}

pub fn login_user(db: &Database, email: String, password: String) -> Result<UserSessions, VCError> {
    let user = db.r_transaction().unwrap().get().secondary::<User>(UserKey::email, &email[..])?;
    let user = match user {
        Some(user) => user,
        None => return Err(VCError::UserError("User login info incorrect".to_string()))
    };

    let parsed_hash = match PasswordHash::new(&user.hashed_password) {
        Ok(parsed_hash) => parsed_hash,
        Err(err) => return Err(VCError::PasswordError(err.to_string()))
    };

    match Argon2::default().verify_password(password.as_bytes(), &parsed_hash) {
        Ok(_) => (),
        Err(err) => return Err(VCError::PasswordError(err.to_string()))
    };

    let user_session = generate_session(&user);
    
    let rw = db.rw_transaction()?;
    rw.insert(user_session.clone())?;
    rw.commit()?;

    Ok(user_session)
}

fn generate_session(user: &User) -> UserSessions {
    let now = Utc::now();
    let token = rand::random::<u128>();

    UserSessions {
        user_sessions_id: UserSessionsId::new(now),
        user_id: user.user_id,
        session: Session::new(token, now),
    }
}