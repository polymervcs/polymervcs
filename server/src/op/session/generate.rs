use chrono::Utc;
use common::db::{onetomany::usersessions::{UserSessions, UserSessionsId}, session::Session, user::User};

pub fn generate(user: &User) -> UserSessions {
    let now = Utc::now();
    let token = rand::random::<u128>();

    UserSessions {
        user_sessions_id: UserSessionsId::new(now),
        user_id: user.user_id,
        session: Session::new(token, now),
    }
}