use std::fmt;

use email_address::{EmailAddress, Options};

use serde::{Deserialize, Serialize};

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq, Clone)]
#[serde(try_from = "String", into = "String")]
pub struct Email {
    email: EmailAddress,
}

impl Email {
    pub fn new(email: &str) -> Result<Self, anyhow::Error> {
        let email = EmailAddress::parse_with_options(email, Options::default().without_display_text())
            .map_err(|_| anyhow::anyhow!("Enter a valid email address"))?;
        Ok(Self { email })
    }

    #[must_use]
    pub fn as_str(&self) -> &str {
        self.email.as_str()
    }
}

impl TryFrom<String> for Email {
    type Error = anyhow::Error;

    fn try_from(email: String) -> Result<Self, Self::Error> {
        Self::new(&email)
    }
}

impl From<Email> for String {
    fn from(email: Email) -> Self {
        email.email.into()
    }
}

impl fmt::Display for Email {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.email.as_str())
    }
}
