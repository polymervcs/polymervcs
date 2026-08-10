use validator::{Validate, ValidationError};
pub use zxcvbn::Score;

use serde::{Deserialize, Serialize};
use zxcvbn::zxcvbn;

#[derive(Debug, Serialize, Deserialize, Validate, Clone)]
pub struct Signin {
    #[validate(email)]
    pub email: String,
    #[validate(custom(function = "validate_password", code = "password"))]
    pub password: String,
}

pub fn validate_password(password: &str) -> Result<(), ValidationError>{
    match get_password_strength(&password) {
        Score::Three | Score::Four => Ok(()),
        _ => Err(ValidationError::new("Password too weak")),
    }
}

pub fn get_password_strength(password: &str) -> Score {
    zxcvbn(&password, &[]).score()
}