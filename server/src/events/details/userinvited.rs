use common::db::user::UserId;
use serde::Serialize;

use crate::events::eventrole::EventRole;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct UserInvited {
    pub target_user_id: UserId,
    pub role: EventRole,
}
