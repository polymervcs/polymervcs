use chrono::prelude::*;
use native_db::{native_db, ToKey};
use native_model::{native_model, Model};
use serde::{Deserialize, Serialize};
use uuid::{NoContext, Timestamp, Uuid};

use crate::db::{session::Session, user::UserId};

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone, Copy)]
pub struct UserSessionsId(pub Uuid);

impl UserSessionsId {
    pub fn default() -> Self {
        Self(Uuid::from_u128(0))
    }

    pub fn new(time: DateTime<Utc>) -> Self {
        let timestamp = Timestamp::from_unix(NoContext, time.timestamp() as u64, time.timestamp_subsec_nanos());
        UserSessionsId(Uuid::new_v7(timestamp))
    }
}

impl ToKey for UserSessionsId {
    fn to_key(&self) -> native_db::Key {
        (&self.0).to_key()
    }
}

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
#[native_model(id = 16, version = 1)]
#[native_db]
pub struct UserSessions {
    #[primary_key]
    pub user_sessions_id: UserSessionsId,
    #[secondary_key]
    pub user_id: UserId,
    #[secondary_key]
    pub session: Session,
}
