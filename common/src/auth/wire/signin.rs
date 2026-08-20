use serde::{Deserialize, Serialize};

use crate::auth::validation::{email::Email, password::Password};

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone)]
pub struct Signin {
    pub email: String,
    pub password: String,
}

impl Signin {
    pub fn new(email: Email, password: Password) -> Self {
        Self { email: email.email, password: password.password }
    }
}