use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::db::user::UserId;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "non-wasm", derive(toasty::Model))]
pub struct InviteToken {
    #[cfg_attr(feature = "non-wasm", key, auto)]
    pub id: Uuid,
    #[cfg_attr(feature = "non-wasm", index, unique)]
    pub encrypted_token: String,
    #[cfg_attr(feature = "non-wasm", index)]
    pub user_id: UserId,
    pub created_at: Timestamp,
    pub expires_at: Timestamp,
}
