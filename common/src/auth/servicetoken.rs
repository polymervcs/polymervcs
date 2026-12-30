use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::{auth::validation::servicename::ServiceName, db::{user::UserId, uuidid::uuid_id}};

pub const SERVICE_TOKEN_PREFIX: &str = "pvcs_";

uuid_id! {
    pub struct ServiceTokenId(Uuid);
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, toasty::Model)]
pub struct ServiceToken {
    #[key]
    pub id: ServiceTokenId,
    #[index]
    pub service_user_id: UserId,
    pub name: ServiceName,
    #[unique]
    #[serde(skip)]
    pub encrypted_token: String,
    pub created_at: Timestamp,
    pub expires_at: Option<Timestamp>,
    pub last_used_at: Option<Timestamp>,
}
