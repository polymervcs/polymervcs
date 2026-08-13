use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{auth::session::SessionId, db::user::UserId};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "non-wasm", derive(toasty::Model))]
pub struct RefreshToken {
    #[cfg_attr(feature = "non-wasm", key, auto)]
    pub id: Uuid,
    #[cfg_attr(feature = "non-wasm", unique)]
    pub token: String,
    pub user_id: UserId,
    pub session_id: SessionId,
    pub created_at: Timestamp,
    pub expires_at: Timestamp,
    pub revoked_at: Option<Timestamp>,
}
