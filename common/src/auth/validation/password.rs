use secrecy::{ExposeSecret, SecretString};
use serde::Deserialize;

#[derive(Debug, Clone, Deserialize)]
#[serde(try_from = "String")]
pub struct Password {
    password: SecretString,
}

impl Password {
    pub fn new(password: &str) -> Result<Self, anyhow::Error> {
        Self::try_from(password.to_owned())
    }

    #[must_use]
    pub fn expose_secret(&self) -> &str {
        self.password.expose_secret()
    }
}

impl TryFrom<String> for Password {
    type Error = anyhow::Error;

    // Moves the password in, so no other copy is left behind to be dropped without being wiped.
    fn try_from(password: String) -> Result<Self, Self::Error> {
        if password.is_empty() {
            return Err(anyhow::anyhow!("Enter a password"));
        }
        Ok(Self { password: SecretString::from(password) })
    }
}
