use chrono::{DateTime, TimeDelta, Utc};
use serde::{Deserialize, Serialize};

use super::user::User;

#[derive(Debug, Default, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub struct Session {
    pub access_token: String,
    pub token_type: String,
    pub expiration: DateTime<Utc>,
    pub refresh_token: String,
    pub user: User,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct SupabaseSession {
    pub access_token: String,
    pub token_type: String,
    pub expires_in: i32,
    pub refresh_token: String,
    pub user: User,
}

impl From<SupabaseSession> for Session {
    fn from(value: SupabaseSession) -> Self {
        let expiration = Utc::now() + TimeDelta::seconds(value.expires_in.into());
        
        Self {
            access_token: value.access_token,
            token_type: value.token_type,
            expiration,
            refresh_token: value.refresh_token,
            user: value.user,
        }
    }
}