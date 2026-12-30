use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::{auth::{role::RoleId, validation::servicename::ServiceName}, db::user::UserId};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, toasty::Model)]
pub struct ServiceUser {
    #[key]
    pub id: UserId,
    #[unique]
    pub name: ServiceName,
    #[index]
    pub role_id: RoleId,
    pub created_at: Timestamp,
}
