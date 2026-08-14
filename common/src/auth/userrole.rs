use ignorable::PartialEq;
use serde::{Deserialize, Serialize};

use crate::{auth::{role::{Role, RoleId}, user::User}, db::user::UserId};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, toasty::Model)]
#[key(user_id, role_id)]
pub struct UserRole {
    #[index]
    #[unique]
    pub user_id: UserId,

    #[index]
    #[unique]
    pub role_id: RoleId,

    #[belongs_to(key = role_id, references = id)]
    #[ignored(PartialEq)]
    #[serde(skip)]
    role: toasty::Deferred<Role>,

    #[belongs_to(key = user_id, references = id)]
    #[ignored(PartialEq)]
    #[serde(skip)]
    user: toasty::Deferred<User>,
}
