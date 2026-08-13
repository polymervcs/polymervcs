use serde::{Deserialize, Serialize};
use validator::Validate;

use crate::auth::signin::validate_password;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Validate)]
pub struct AcceptInvite {
    pub token: String,
    #[validate(custom(function = "validate_password", code = "password"))]
    pub password: String,
}
