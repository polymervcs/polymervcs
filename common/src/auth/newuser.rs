use serde::{Deserialize, Serialize};
use validator::Validate;

use crate::auth::role::RoleId;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Validate)]
pub struct NewUser {
    #[validate(email)]
    pub email: String,
    pub role_id: RoleId,
}
