use std::fmt::Display;

use chrono::prelude::*;
use native_db::{native_db, Database, ToKey};
use native_model::{native_model, Model};
use serde::{Deserialize, Serialize};
use uuid::{NoContext, Timestamp, Uuid};

use crate::pvcserror::PVCSError;

#[derive(Serialize, Deserialize, PartialEq, Eq, Debug, Clone, Copy, Hash)]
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

impl Display for UserId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0.to_string())
    }
}

impl ToKey for UserId {
    fn to_key(&self) -> native_db::Key {
        (&self.0).to_key()
    }
}

impl ToKey for &UserId {
    fn to_key(&self) -> native_db::Key {
        (&self.0).to_key()
    }
}

#[derive(Serialize, Deserialize, PartialEq, Eq, Debug, Clone, Hash)]
#[native_model(id = 1005, version = 1)]
#[native_db]
pub struct User {
    #[primary_key]
    pub user_id: UserId,
    #[secondary_key(unique)]
    pub email: String,
    pub creation_time: DateTime<Utc>,
}

impl User {
    pub fn get(db: &Database, email: &String) -> Result<Option<User>, PVCSError> {
        Ok(db.r_transaction().unwrap().get().secondary::<User>(UserKey::email, email)?)
    }
}