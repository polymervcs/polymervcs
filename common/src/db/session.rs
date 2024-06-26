use chrono::{DateTime, Utc};
use native_db::{native_db, ToKey};
use native_model::{native_model, Model};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, Clone, PartialEq, Eq, Debug)]
#[native_model(id = 26, version = 1)]
#[native_db]
pub struct Session {
    #[primary_key]
    key: u128,
    pub exp: DateTime<Utc>
}

impl Session {
    pub fn new(key: u128, exp: DateTime<Utc>) -> Self {
        Self { key, exp, }
    }
}

impl ToKey for Session {
    fn to_key(&self) -> native_db::Key {
        (&self.key).to_key()
    }
}
