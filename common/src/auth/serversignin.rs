use validator::Validate;
pub use zxcvbn::Score;

use serde::{Deserialize, Serialize};

use crate::auth::validate_password;

#[derive(Debug, Serialize, Deserialize, PartialEq, Validate, Clone)]
pub struct ServerSignin {
    #[validate(url)]
    pub server_url: String,
    #[validate(email)]
    pub email: String,
    #[validate(custom(function = validate_password, code = "password"))]
    pub password: String,
}