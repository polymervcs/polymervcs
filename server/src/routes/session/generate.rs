use chrono::{TimeDelta, Utc};
use common::db::user::User;

use crate::auth_db::usersession::UserSession;

pub fn generate(user: &User) -> UserSession {
    let now = Utc::now();

    UserSession {
        key: rand::random::<u128>(),
        expiration: now + TimeDelta::days(1),
        user_id: user.user_id,
    }
}