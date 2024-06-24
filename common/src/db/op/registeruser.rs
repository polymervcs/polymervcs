
use chrono::Utc;
use native_db::Database;

use crate::{db::user::{User, UserId, UserKey}, vcerror::VCError};

use super::hash;

pub fn register_user(db: &Database, email: String, password: String) -> Result<(), VCError> {
    if let Ok(_) = db.r_transaction().unwrap().get().secondary::<User>(UserKey::get_secondary_key_email, &email[..]) {
        return Err(VCError::UserError("User already exists".to_string()));
    }

    let now = Utc::now();
    let rw = db.rw_transaction()?;
    rw.insert(User {
        user_id: UserId::new(now),
        creation_time: now,
        email,
        hashed_password: hash(password.as_bytes()),
    })?;
    rw.commit()?;

    Ok(())
}
