use serde::{Deserialize, Serialize};
use url::Url;

use crate::db::user::User;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub struct ServerConnection {
    pub server_url: Url,
    pub user: User,
}

impl std::fmt::Display for ServerConnection {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{} | {} | {}", self.server_url.to_string(), self.user.email, self.user.user_id)
    }
}