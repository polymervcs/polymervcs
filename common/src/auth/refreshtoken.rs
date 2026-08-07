use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::db::user::UserId;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, toasty::Model)]
pub struct RefreshToken {
    #[key]
    pub id: Uuid,
    pub token: String,
    pub user_id: UserId,
    pub created_at: Timestamp,
    pub expires_at: Timestamp,
}
