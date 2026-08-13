use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::db::user::UserId;

#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize, toasty::Model)]
pub struct User {
    #[key]
    #[auto]
    pub id: UserId,
    pub aud: String,
    pub role: String,
    #[index]
    pub email: String,
    #[serde(skip)]
    pub encrypted_password: String,
    pub confirmed_at: Option<Timestamp>,
    pub last_sign_in_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}