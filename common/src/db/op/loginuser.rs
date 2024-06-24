use argon2::{Argon2, PasswordHash, PasswordVerifier };
use native_db::Database;

use crate::{db::user::{User, UserKey}, vcerror::VCError};

pub fn login_user(db: &Database, email: String, password: String) -> Result<(), VCError> {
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
        Ok(_) => Ok(()),
        Err(err) => return Err(VCError::PasswordError(err.to_string()))
    }   
}