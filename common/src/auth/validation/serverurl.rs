use std::fmt;

use nutype::nutype;
use serde::{Deserialize, Serialize};
use url::{Host, Position, Url};

// A server's address without its scheme, like `pvcs.example.com` or `192.168.1.20:3000`. Servers are only reached by
// domain name with TLS, and without TLS only by IP address, so the scheme follows from the host.
#[nutype(
    sanitize(with = normalize),
    validate(with = check, error = ServerUrlError),
    derive(Debug, Clone, PartialEq, Eq, Hash, AsRef, Display, TryFrom, Into, Serialize, Deserialize),
    derive_unchecked(toasty::Embed),
)]
pub struct ServerUrl(String);

impl ServerUrl {
    #[must_use]
    pub fn as_str(&self) -> &str {
        self.as_ref()
    }

    pub fn to_url(&self) -> Result<Url, anyhow::Error>  {
        Ok(parse(self.as_str())?)
    }

    pub fn extend<I>(&self, segments: I) -> Result<ExtendedServerUrl, anyhow::Error> where I: IntoIterator, I::Item: AsRef<str>, {
        let mut url = self.to_url()?;
        url.path_segments_mut().map_err(|()| anyhow::anyhow!("{self} can't have a path"))?.pop_if_empty().extend(segments);
        Ok(ExtendedServerUrl { extended_server_url: url.to_string()})
    }
}

// Why an address isn't one `ServerUrl::try_new` accepts.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ServerUrlError(String);

impl fmt::Display for ServerUrlError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl std::error::Error for ServerUrlError {}

// The address in the form it's stored, or as it was if it isn't one, for `check` to refuse.
fn normalize(address: String) -> String {
    match parse(&address) {
        Ok(url) => url[Position::BeforeHost..].trim_end_matches('/').to_owned(),
        Err(_) => address,
    }
}

fn check(address: &str) -> Result<(), ServerUrlError> {
    parse(address).map(|_| ())
}

// Domain names are only served over TLS. IP addresses, and localhost since it only ever means this machine, are
// served without it.
#[must_use]
pub fn needs_tls(host: &Host<&str>) -> bool {
    match host {
        Host::Domain(domain) => {
            let domain = domain.trim_end_matches('.').to_ascii_lowercase();
            domain != "localhost" && !domain.ends_with(".localhost")
        },
        Host::Ipv4(_) | Host::Ipv6(_) => false,
    }
}

// Any scheme typed is dropped, since the host decides it.
fn parse(address: &str) -> Result<Url, ServerUrlError> {
    let address = address.trim();
    if address.is_empty() {
        return Err(ServerUrlError("Enter a server address, like pvcs.example.com or 192.168.1.20:3000".to_owned()));
    }
    let invalid = || ServerUrlError(format!("{address} isn't a server address, like pvcs.example.com or 192.168.1.20:3000"));
    // `://` can also be in a path, after text that can't be a scheme.
    let without_scheme = match address.split_once("://") {
        Some((scheme, rest)) if scheme.eq_ignore_ascii_case("http") || scheme.eq_ignore_ascii_case("https") => rest,
        Some((scheme, _)) if is_scheme(scheme) => return Err(invalid()),
        _ => address,
    };
    let url = Url::parse(&format!("http://{without_scheme}")).map_err(|_| invalid())?;
    let host = url.host().ok_or_else(invalid)?;
    if !url.username().is_empty() || url.password().is_some() || url.query().is_some() || url.fragment().is_some() {
        return Err(invalid());
    }
    if !needs_tls(&host) {
        return Ok(url);
    }
    // Parsed again, so a port that's only the default for http stays.
    Url::parse(&format!("https://{without_scheme}")).map_err(|_| invalid())
}

// A letter, then letters, digits, `+`, `-` and `.` (RFC 3986).
fn is_scheme(text: &str) -> bool {
    let mut chars = text.chars();
    chars.next().is_some_and(|c| c.is_ascii_alphabetic())
        && chars.all(|c| c.is_ascii_alphanumeric() || matches!(c, '+' | '-' | '.'))
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq, Hash, Clone)]
pub struct ExtendedServerUrl {
    pub extended_server_url: String,
}
