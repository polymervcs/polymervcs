use secrecy::{ExposeSecret, SecretString};
use serde::{Deserialize, Serialize, Serializer};

use crate::auth::servicetoken::ServiceToken;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CreatedServiceToken {
    pub service_token: ServiceToken,
    #[serde(serialize_with = "serialize_exposed")]
    token: SecretString,
}

impl CreatedServiceToken {
    #[must_use]
    pub fn new(service_token: ServiceToken, token: SecretString) -> Self {
        Self { service_token, token }
    }

    #[must_use]
    pub fn expose_secret(&self) -> &str {
        self.token.expose_secret()
    }
}

fn serialize_exposed<S: Serializer>(token: &SecretString, serializer: S) -> Result<S::Ok, S::Error> {
    serializer.serialize_str(token.expose_secret())
}
