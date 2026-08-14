use ignorable::PartialEq;
use jiff::Timestamp;
use serde::{Deserialize, Serialize};

use crate::{auth::{role::Role, userrole::UserRole}, db::user::UserId};

#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize, toasty::Model)]
pub struct User {
    #[key]
    #[auto]
    pub id: UserId,
    pub aud: String,
    #[index]
    pub email: String,
    #[serde(skip)]
    pub encrypted_password: String,
    pub confirmed_at: Option<Timestamp>,
    pub last_sign_in_at: Option<Timestamp>,
    pub created_at: Timestamp,
    pub updated_at: Timestamp,

    #[ignored(PartialEq)]
    #[serde(skip)]
    #[has_one]
    pub user_role: toasty::Deferred<UserRole>,

    #[ignored(PartialEq)]
    #[serde(skip)]
    #[has_one(via = user_role.role)]
    pub role: toasty::Deferred<Role>,
}