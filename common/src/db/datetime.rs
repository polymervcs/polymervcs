use jiff::tz::TimeZone;
use serde::{Deserialize, Serialize};

#[derive(Serialize, Default, Deserialize, Eq, PartialEq, Debug, Clone, Hash, PartialOrd, Ord, toasty::Embed)]
pub struct DateTime(pub jiff::Timestamp);

impl DateTime {
    pub fn get_date(&self) -> jiff::Timestamp {
        self.0.to_zoned(TimeZone::UTC).start_of_day().expect("Could not create date").timestamp()
    }
}
