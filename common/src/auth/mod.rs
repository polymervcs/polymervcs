pub mod loginsession;
#[cfg(feature = "non-wasm")]
pub mod refreshtoken;
pub mod requiredclaims;
pub mod user;

use std::time::Duration;

use jiff::Timestamp;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

pub const REFRESH_TOKEN_TTL: Duration = Duration::from_hours(24);
pub const AUTH_TOKEN_TTL: Duration = Duration::from_hours(1);

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Signin {
    pub email: String,
    pub password: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "non-wasm", derive(toasty::Model))]
pub struct Session {
    #[cfg_attr(feature = "non-wasm", key)]
    pub id: Uuid,
    pub user_id: Uuid,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
    pub factor_id: Option<Uuid>,
    pub aal: Option<String>,
    pub refreshed_at: Option<Timestamp>,
}