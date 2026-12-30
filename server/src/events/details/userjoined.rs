use common::db::user::UserId;
use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct UserJoined {
    pub target_user_id: UserId,
}
