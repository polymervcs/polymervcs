use common::db::user::UserId;
use serde::Serialize;

use crate::events::userpasswordresetcause::UserPasswordResetCause;
#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct UserPasswordReset {
    pub cause: UserPasswordResetCause,
    pub target_user_id: UserId,
}
