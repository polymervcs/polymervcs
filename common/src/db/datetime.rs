use jiff::tz::TimeZone;
use native_db::*;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Default, Deserialize, Eq, PartialEq, Debug, Clone, Hash, PartialOrd, Ord)]
pub struct DateTime(pub jiff::Timestamp);

impl ToKey for DateTime {
    fn to_key(&self) -> Key {
        Key::new(self.0.as_millisecond().to_be_bytes().to_vec())
    }

    fn key_names() -> Vec<String> {
        vec!["DateTime".to_string()]
    }
}

impl DateTime {
    pub fn get_date(&self) -> jiff::Timestamp {
        self.0.to_zoned(TimeZone::UTC).start_of_day().expect("Could not create date").timestamp()
    }
}
