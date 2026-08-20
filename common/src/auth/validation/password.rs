use validator::Validate;

use serde::{Deserialize, Serialize};

use crate::auth::validate_password;

#[derive(Debug, Serialize, Deserialize, PartialEq, Validate, Clone)]
pub struct Password {
    #[validate(custom(function = validate_password))]
    pub password: String,
}