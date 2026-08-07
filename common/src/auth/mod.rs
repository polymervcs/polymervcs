pub mod loginsession;
pub mod refreshtoken;
pub mod requiredclaims;

use std::time::Duration;

use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::db::user::UserId;

pub const REFRESH_TOKEN_TTL: Duration = Duration::from_hours(24);
pub const AUTH_TOKEN_TTL: Duration = Duration::from_hours(1);
pub const PRIVATE_KEY_FILE: &str = "private_key.pem";
pub const PUBLIC_KEY_FILE: &str = "public_key.pem";


pub fn auth_models() -> toasty::ModelSet {
    toasty::models!(
        User,
        Session,
    )
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Signin {
    pub email: String,
    pub password: String,
}

#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize, toasty::Model)]
#[table = "selfmanagedusers"]
pub struct User {
    #[key]
    pub id: UserId,
    pub aud: String,
    pub role: String,
    #[index]
    pub email: String,
    pub encrypted_password: String,
    pub email_confirmed_at: Option<String>,
    pub confirmed_at: Option<String>,
    pub last_sign_in_at: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, toasty::Model)]
pub struct Session {
    #[key]
    pub id: Uuid,
    pub user_id: Uuid,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
    pub factor_id: Option<Uuid>,
    pub aal: Option<String>,
    pub refreshed_at: Option<Timestamp>,
}
