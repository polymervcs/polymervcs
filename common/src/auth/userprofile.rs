use serde::{Deserialize, Serialize};

use crate::auth::{role::Role, user::User};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UserProfile {
    pub user: User,
    pub role: Option<Role>,
    pub session_count: usize,
}
