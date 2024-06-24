use bytes::Bytes;
use chrono::prelude::*;
use native_db::*;
use native_model::*;
use serde::{Deserialize, Serialize};
use uuid::{NoContext, Timestamp, Uuid};

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone, Copy)]
pub struct UserId(pub Uuid);

impl UserId {
    pub fn default() -> Self {
        UserId(Uuid::from_u128(0))
    }

    pub fn new(time: DateTime<Utc>) -> Self {
        let timestamp = Timestamp::from_unix(NoContext, time.timestamp() as u64, time.timestamp_subsec_nanos());
        UserId(Uuid::new_v7(timestamp))
    }
}

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
#[native_model(id = 26, version = 1)]
#[native_db(
    primary_key(get_primary_key),
    secondary_key(get_secondary_key_email, unique)
)]
pub struct User {
    pub user_id: UserId,
    pub creation_time: DateTime<Utc>,
    pub email: String,
    pub hashed_password: String,
}

impl User {
    pub fn get_primary_key(&self) -> Uuid {
        self.user_id.0
    }

    pub fn get_secondary_key_email(&self) -> &str {
        &self.email[..]
    }
}