use std::fmt::Display;
use std::str::FromStr;

use native_db::*;
use native_model::{native_model, Model};
use serde::{Deserialize, Serialize};
use uuid::{NoContext, Timestamp, Uuid};

use crate::pvcserror::PVCSError;
use crate::db::datetime::DateTime;

#[derive(Serialize, Deserialize, PartialEq, Eq, Debug, Clone, Copy, Hash, Default, toasty::Embed)]
pub struct UserId(pub Uuid);

impl UserId {
    pub fn default() -> Self {
        UserId(Uuid::from_u128(0))
    }

    pub fn new(time: DateTime) -> Self {
        let timestamp = Timestamp::from_unix(NoContext, time.0.as_second() as u64, time.0.subsec_nanosecond() as u32);
        UserId(Uuid::new_v7(timestamp))
    }
}

impl From<String> for UserId {
    fn from(user_id: String) -> Self {
        Self(Uuid::from_str(&user_id).unwrap())
    }
}

impl From<&String> for UserId {
    fn from(user_id: &String) -> Self {
        Self(Uuid::from_str(user_id).unwrap())
    }
}

impl Display for UserId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0.to_string())
    }
}

impl ToKey for UserId {
    fn to_key(&self) -> Key {
        Key::new(self.0.as_bytes().to_vec())
    }

    fn key_names() -> Vec<String> {
        vec!["UserId".to_string()]
    }
}

impl ToKey for &UserId {
    fn to_key(&self) -> Key {
        Key::new(self.0.as_bytes().to_vec())
    }

    fn key_names() -> Vec<String> {
        vec!["UserId".to_string()]
    }
}

#[derive(Serialize, Deserialize, PartialEq, Eq, Debug, Clone, Hash)]
#[native_model(id = 1006, version = 1)]
#[native_db]
pub struct User {
    #[primary_key]
    pub user_id: UserId,
    #[secondary_key(unique)]
    pub email: String,
    pub creation_time: DateTime,
}

impl User {
    pub fn get(db: &Database, email: String) -> Result<Option<User>, PVCSError> {
        Ok(db.r_transaction().unwrap().get().secondary::<User>(UserKey::email, email)?)
    }
}