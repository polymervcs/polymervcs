use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::db::user::UserId;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, toasty::Model)]
pub struct PasswordResetToken {
    #[key]
    #[auto]
    pub id: Uuid,
    #[index]
    #[unique]
    pub encrypted_token: String,
    #[index]
    pub user_id: UserId,
    pub created_at: Timestamp,
    pub expires_at: Timestamp,
}
