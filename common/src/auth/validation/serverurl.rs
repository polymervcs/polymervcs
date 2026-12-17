use url::{Host, Position, Url};
use validator::{Validate, ValidationError};

use serde::{Deserialize, Serialize};


// A server's address without its scheme, like `pvcs.example.com` or `192.168.1.20:3000`. Servers are only reached by
// domain name with TLS, and without TLS only by IP address, so the scheme follows from the host.
#[derive(Debug, Serialize, Deserialize, PartialEq, Eq, Hash, Validate, Clone, toasty::Embed)]
pub struct ServerUrl {
    #[validate(custom(function = "validate_server_url"))]
    pub server_url: String,
}

impl ServerUrl {
    pub fn new(address: &str) -> Result<Self, anyhow::Error> {
        let url = parse(address)?;
        Ok(Self { server_url: url[Position::BeforeHost..].trim_end_matches('/').to_owned() })
    }

    pub fn to_url(&self) -> Result<Url, anyhow::Error>  {
        parse(&self.server_url)
    }

    pub fn extend<I>(&self, segments: I) -> Result<ExtendedServerUrl, anyhow::Error> where I: IntoIterator, I::Item: AsRef<str>, {
        let mut url = self.to_url()?;
        url.path_segments_mut().map_err(|()| anyhow::anyhow!("{} can't have a path", self.server_url))?.pop_if_empty().extend(segments);
        Ok(ExtendedServerUrl { extended_server_url: url.to_string()})
    }
}

// Domain names are only served over TLS. IP addresses, and localhost since it only ever means this machine, are
// served without it.
pub fn needs_tls(host: &Host<&str>) -> bool {
    match host {
        Host::Domain(domain) => {
            let domain = domain.trim_end_matches('.').to_ascii_lowercase();
            domain != "localhost" && !domain.ends_with(".localhost")
        },
        Host::Ipv4(_) | Host::Ipv6(_) => false,
    }
}

fn validate_server_url(address: &str) -> Result<(), ValidationError> {
    parse(address).map(|_| ()).map_err(|err| ValidationError::new("server_url").with_message(err.to_string().into()))
}

// Any scheme typed is dropped, since the host decides it. Addresses saved with a scheme still parse.
fn parse(address: &str) -> Result<Url, anyhow::Error> {
    let address = address.trim();
    if address.is_empty() {
        return Err(anyhow::anyhow!("Enter a server address, like pvcs.example.com or 192.168.1.20:3000"));
    }
    let invalid = || anyhow::anyhow!("{address} isn't a server address, like pvcs.example.com or 192.168.1.20:3000");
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
