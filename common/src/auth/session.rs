use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::db::user::UserId;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "non-wasm", derive(toasty::Embed))]
pub struct SessionId(Uuid);

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "non-wasm", derive(toasty::Model))]
pub struct Session {
    #[cfg_attr(feature = "non-wasm", key, auto)]
    pub id: SessionId,
    pub user_id: UserId,
    pub created_at: Timestamp,
    pub updated_at: Option<Timestamp>,
    pub factor_id: Option<Uuid>,
    pub aal: String,
    pub refreshed_at: Option<Timestamp>,
}