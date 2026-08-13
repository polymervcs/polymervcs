use serde::{Deserialize, Serialize};

use crate::auth::user::User;

/// A user together with the names of the roles it has been granted.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct UserWithRoles {
    pub user: User,
    pub roles: Vec<String>,
}
