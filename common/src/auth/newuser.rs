use serde::{Deserialize, Serialize};
use validator::Validate;

/// A user an administrator is inviting to the server. The user chooses their
/// own password when they redeem the invite token they are emailed.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Validate)]
pub struct NewUser {
    #[validate(email)]
    pub email: String,
    #[validate(length(min = 1))]
    pub role_name: String,
}
