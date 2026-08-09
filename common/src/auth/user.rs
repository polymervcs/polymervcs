use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::db::user::UserId;

#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "non-wasm", derive(toasty::Model), table = "selfmanagedusers")]
pub struct User {
    #[cfg_attr(feature = "non-wasm", key)]
    pub id: UserId,
    pub aud: String,
    pub role: String,
    #[cfg_attr(feature = "non-wasm", index)]
    pub email: String,
    // Never leaves the server: absent from the wasm build entirely, and skipped by
    // serde so it cannot ride along in the `LoginSession` sent to the browser.
    #[cfg(feature = "non-wasm")]
    #[serde(skip)]
    pub encrypted_password: String,
    pub email_confirmed_at: Option<Timestamp>,
    pub confirmed_at: Option<Timestamp>,
    pub last_sign_in_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,
}