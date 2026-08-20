use validator::Validate;

use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize, PartialEq, Validate, Clone)]
pub struct Email {
    #[validate(email)]
    pub email: String,
}