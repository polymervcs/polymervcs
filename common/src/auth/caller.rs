use serde::{Deserialize, Serialize};

use crate::{auth::{serviceuser::ServiceUser, user::User}, db::user::UserId};

/// Who's making a request: a `User` or a `ServiceUser`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Caller {
    pub id: UserId,
    pub name: String,
}

impl From<User> for Caller {
    fn from(user: User) -> Self {
        Self { id: user.id, name: user.email }
    }
}

impl From<ServiceUser> for Caller {
    fn from(service_user: ServiceUser) -> Self {
        Self { id: service_user.id, name: service_user.name.into() }
    }
}
