use serde::{Deserialize, Serialize};

use crate::auth::user::User;

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Invite {
    pub user: User,
    pub delivery: InviteDelivery,
}

/// The link is only handed back when it was not emailed, so the inviter can pass it on themselves.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum InviteDelivery {
    Emailed,
    NoMailer { link: String },
    EmailFailed { link: String },
}

impl InviteDelivery {
    pub fn unsent_link(&self) -> Option<&str> {
        match self {
            InviteDelivery::Emailed => None,
            InviteDelivery::NoMailer { link } | InviteDelivery::EmailFailed { link } => Some(link),
        }
    }
}
