use serde::{Deserialize, Serialize};

use crate::auth::{linkdelivery::LinkDelivery, user::User};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Invite {
    pub user: User,
    pub delivery: LinkDelivery,
}
