use argon2::{Argon2, PasswordHash, PasswordVerifier };
use bytes::Bytes;
use chrono::Utc;
use jsonwebtoken::{encode, Algorithm, EncodingKey, Header};
use native_db::Database;
use serde::{Deserialize, Serialize};

use crate::{db::user::{User, UserKey}, vcerror::VCError};

#[derive(Debug, Deserialize, Serialize)]
struct Claims {
    sub: String,
    exp: usize,
}

pub fn login_user(db: &Database, jwt_secret: Bytes, email: String, password: String) -> Result<String, VCError> {
    let user = db.r_transaction().unwrap().get().secondary::<User>(UserKey::get_secondary_key_email, &email[..])?;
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

    Ok(generate_token(&user, jwt_secret)?)
}

fn generate_token(user: &User, jwt_secret: Bytes) -> Result<String, VCError> {
    let expiration = Utc::now()
        .checked_add_signed(chrono::Duration::days(1)) // TODO: Replace with refresh tokens or some other scheme 
        .expect("valid timestamp")
        .timestamp();

    let claims = Claims {
        sub: user.user_id.0.to_string(),
        exp: expiration as usize,
    };

    let header = Header::new(Algorithm::HS512);
    encode(&header, &claims, &EncodingKey::from_secret(&jwt_secret[..]))
        .map_err(|err| VCError::PasswordError(err.to_string()))
}