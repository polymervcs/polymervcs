use common::db::user::UserId;
use serde::Serialize;

use crate::events::eventrole::EventRole;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct UserRoleChanged {
    pub target_user_id: UserId,
    pub role: EventRole,
    pub old_role: EventRole,
}
