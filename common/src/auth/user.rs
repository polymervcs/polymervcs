use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::db::user::UserId;

#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "non-wasm", derive(toasty::Model))]
pub struct User {
    #[cfg_attr(feature = "non-wasm", key, auto)]
    pub id: UserId,
    pub aud: String,
    pub role: String,
    #[cfg_attr(feature = "non-wasm", index)]
    pub email: String,
    #[cfg(feature = "non-wasm")]
    #[serde(skip)]
    pub encrypted_password: String,
    pub confirmed_at: Option<Timestamp>,
    pub last_sign_in_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}