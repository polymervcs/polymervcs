#[cfg(feature = "non-wasm")]
use ignorable::PartialEq;
use serde::{Deserialize, Serialize};

use crate::{auth::role::RoleId, db::user::UserId};
#[cfg(feature = "non-wasm")]
use crate::auth::{role::Role, user::User};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
#[cfg_attr(feature = "non-wasm", derive(toasty::Model))]
#[cfg_attr(feature = "non-wasm", key(user_id, role_id))]
pub struct UserRole {
    #[cfg_attr(feature = "non-wasm", index)]
    pub user_id: UserId,

    #[cfg_attr(feature = "non-wasm", index)]
    pub role_id: RoleId,
    
    #[cfg(feature = "non-wasm")]
    #[cfg_attr(feature = "non-wasm", belongs_to(key = role_id, references = id))]
    #[ignored(PartialEq)]
    #[serde(skip)]
    role: toasty::Deferred<Role>,

    #[cfg(feature = "non-wasm")]
    #[cfg_attr(feature = "non-wasm", belongs_to(key = user_id, references = id))]
    #[ignored(PartialEq)]
    #[serde(skip)]
    user: toasty::Deferred<User>,
}