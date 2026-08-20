use validator::Validate;

use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize, PartialEq, Validate, Clone)]
pub struct ServerUrl {
    #[validate(url)]
    pub server_url: String,
}