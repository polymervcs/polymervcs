use chrono::{NaiveTime, Utc};
use native_db::*;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Default, Deserialize, Eq, PartialEq, Debug, Clone, Hash, PartialOrd, Ord)]
pub struct DateTime(pub chrono::DateTime<chrono::Utc>);

impl ToKey for DateTime {
    fn to_key(&self) -> Key {
        Key::new(self.0.timestamp_millis().to_be_bytes().to_vec())
    }

    fn key_names() -> Vec<String> {
        vec!["DateTime".to_string()]
    }
}

impl DateTime {
    pub fn get_date(&self) -> chrono::DateTime<Utc> {
        self.0.with_time(NaiveTime::MIN).single().expect("Could not create date")
    }
}