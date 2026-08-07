use serde::{Deserialize, Serialize};
use url::Url;

#[derive(Debug, Serialize, Deserialize)]
pub(crate) struct STMP {
    pub server_url: Url,
    pub username: String,
    pub password: String,
}

impl STMP {
    pub fn new(server_url: Option<Url>, username: Option<String>, password: Option<String>) -> Self {
        Self {
            server_url: server_url.expect("STMP Server URL must be defined"),
            username: username.expect("STMP Server Username must be defined"),
            password: password.expect("STMP Server Password must be defined"),
        }
    }
}