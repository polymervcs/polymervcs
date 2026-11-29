use serde::{Deserialize, Serialize};

use crate::auth::{linkdelivery::LinkDelivery, user::User};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct PasswordReset {
    pub user: User,
    pub delivery: LinkDelivery,
}
