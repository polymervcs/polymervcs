use serde::{Deserialize, Serialize};

/// The link is only handed back when it was not emailed, so the sender can pass it on themselves.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub enum LinkDelivery {
    Emailed,
    NoMailer { link: String },
    EmailFailed { link: String },
}

impl LinkDelivery {
    #[must_use]
    pub fn unsent_link(&self) -> Option<&str> {
        match self {
            LinkDelivery::Emailed => None,
            LinkDelivery::NoMailer { link } | LinkDelivery::EmailFailed { link } => Some(link),
        }
    }
}
