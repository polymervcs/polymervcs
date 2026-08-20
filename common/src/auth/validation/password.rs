use validator::Validate;

use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize, PartialEq, Validate, Clone)]
pub struct Password {
    #[validate(length(min = 1))]
    pub password: String,
}