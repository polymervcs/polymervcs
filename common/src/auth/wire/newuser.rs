use serde::{Deserialize, Serialize};

use crate::auth::role::RoleId;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct NewUser {
    pub email: String,
    pub role_id: RoleId,
}
