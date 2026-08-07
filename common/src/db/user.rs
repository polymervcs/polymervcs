use std::fmt::Display;
use std::str::FromStr;

use serde::{Deserialize, Serialize};
use uuid::{NoContext, Timestamp, Uuid};

#[derive(Serialize, Deserialize, PartialEq, Eq, Debug, Clone, Copy, Hash, Default, toasty::Embed)]
pub struct UserId(pub Uuid);


impl UserId {
    pub fn default() -> Self {
        UserId(Uuid::from_u128(0))
    }

    pub fn new(time: jiff::Timestamp) -> Self {
        let timestamp = Timestamp::from_unix(NoContext, time.as_second() as u64, time.subsec_nanosecond() as u32);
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

#[derive(Debug, Default, Clone, Serialize, Deserialize, PartialEq, Eq, Hash, toasty::Model)]
pub struct User {
    #[key]
    pub id: UserId,
    #[unique]
    pub email: String,
    pub creation_time: jiff::Timestamp,
}
