use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::auth::user::User;

#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize)]
pub struct LoginSession {
    pub access_token: String,
    pub token_type: String,
    pub expires_at: Timestamp,
    pub refresh_token: String,
    pub user: User,
}