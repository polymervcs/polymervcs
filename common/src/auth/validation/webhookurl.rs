use std::fmt;

use nutype::nutype;
use url::Url;

/// The address a webhook's events are sent to. It can hold a token, as many services' webhook addresses do, so don't
/// log it.
#[nutype(
    sanitize(with = normalize),
    validate(with = check, error = WebhookUrlError),
    derive(Debug, Clone, PartialEq, Eq, Hash, AsRef, Display, TryFrom, Into, Serialize, Deserialize),
    derive_unchecked(toasty::Embed),
)]
pub struct WebhookUrl(String);

impl WebhookUrl {
    #[must_use]
    pub fn as_str(&self) -> &str {
        self.as_ref()
    }

    pub fn to_url(&self) -> Result<Url, anyhow::Error> {
        Ok(parse(self.as_str())?)
    }
}

/// Why an address isn't one `WebhookUrl::try_new` accepts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct WebhookUrlError(&'static str);

impl fmt::Display for WebhookUrlError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}

impl std::error::Error for WebhookUrlError {}

// The address in the form it's stored, or as it was if it isn't one, for `check` to refuse.
fn normalize(address: String) -> String {
    match parse(&address) {
        Ok(url) => url.into(),
        Err(_) => address,
    }
}

fn check(address: &str) -> Result<(), WebhookUrlError> {
    parse(address).map(|_| ())
}

fn parse(address: &str) -> Result<Url, WebhookUrlError> {
    let address = address.trim();
    if address.is_empty() {
        return Err(WebhookUrlError("Enter the address to send events to, like https://ci.example.com/hook"));
    }
    let url = Url::parse(address).map_err(|_| WebhookUrlError("Enter a full address, like https://ci.example.com/hook"))?;
    if !matches!(url.scheme(), "http" | "https") {
        return Err(WebhookUrlError("Webhook addresses start with https:// or http://"));
    }
    if !url.username().is_empty() || url.password().is_some() {
        return Err(WebhookUrlError("Webhook addresses can't have a username or password"));
    }
    if url.fragment().is_some() {
        return Err(WebhookUrlError("Webhook addresses can't have a # part, as it's never sent"));
    }
    Ok(url)
}
