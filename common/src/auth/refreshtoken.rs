use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{auth::session::SessionId, db::user::UserId};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, toasty::Model)]
pub struct RefreshToken {
    #[key]
    #[auto]
    pub id: Uuid,
    #[unique]
    pub token: String,
    pub user_id: UserId,
    pub session_id: SessionId,
    pub created_at: Timestamp,
    pub expires_at: Timestamp,
    pub revoked_at: Option<Timestamp>,
}
