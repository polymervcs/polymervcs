pub mod acceptinvite;
pub mod invitetoken;
pub mod loginsession;
pub mod newuser;
pub mod permission;
pub mod refreshtoken;
pub mod requiredclaims;
pub mod role;
pub mod rolepermission;
pub mod session;
pub mod signin;
pub mod user;
pub mod userrole;

use std::time::Duration;

use validator::ValidationError;
use zxcvbn::{Score, zxcvbn};

pub const REFRESH_TOKEN_TTL: Duration = Duration::from_hours(24);
pub const AUTH_TOKEN_TTL: Duration = Duration::from_hours(1);
pub const INVITE_TOKEN_TTL: Duration = Duration::from_hours(24 * 7);

pub const CLIENT_REFRESH_CHECK_INTERVAL: Duration = Duration::from_mins(5);

pub fn validate_password(password: &str) -> Result<(), ValidationError>{
    match get_password_strength(&password) {
        Score::Three | Score::Four => Ok(()),
        _ => Err(ValidationError::new("Password too weak")),
    }
}

pub fn get_password_strength(password: &str) -> Score {
    zxcvbn(&password, &[]).score()
}