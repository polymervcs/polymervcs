use lettre::Address;
use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct SMTP {
    pub server_url: String,
    // Also the From address.
    pub username: Address,
    pub password: String,
}

impl SMTP {
    pub fn new(server_url: Option<String>, username: Option<String>, password: Option<String>) -> Option<SMTP> {
        match (server_url, username, password) {
            (None, None, None) => None,
            (None, _, _) => panic!("SMTP Server URL must be defined as an environment variable or CLI argument"),
            (_, None, _) => panic!("SMTP Server Username must be defined as an environment variable or CLI argument"),
            (_, _, None) => panic!("SMTP Server Password must be defined as an environment variable or CLI argument"),
            (Some(server_url), Some(username), Some(password)) => {
                let Ok(username) = username.parse() else {
                    panic!("SMTP Username '{username}' must be an email address, it is used as the From address");
                };
                Some(Self { server_url, username, password })
            },
        }
    }
}