use std::fmt::Display;
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use uuid::{NoContext, Timestamp, Uuid};

#[derive(Serialize, Deserialize, PartialEq, Eq, Debug, Clone, Copy, Hash, Default, toasty::Embed)]
pub struct UserId(pub Uuid);


impl UserId {
    pub const fn default() -> Self {
        UserId(Uuid::from_u128(0))
    }

    pub fn new(time: &jiff::Timestamp) -> Self {
        let timestamp = Timestamp::from_unix(NoContext, time.as_second() as u64, time.subsec_nanosecond() as u32);
        UserId(Uuid::new_v7(timestamp))
    }
}

impl FromStr for UserId {
    type Err = uuid::Error;

    fn from_str(user_id: &str) -> Result<Self, Self::Err> {
        Uuid::from_str(user_id).map(Self)
    }
}

impl Display for UserId {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.0.to_string())
    }
}
