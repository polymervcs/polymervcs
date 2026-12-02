use anyhow::bail;
use serde::{Deserialize, Serialize};
use url::Url;

// The Cert Warden server that the tls_domain certificate is downloaded from, with TLSType::CertWarden.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct CertWarden {
    // Where Cert Warden is reached, such as https://certwarden.example.com:4055.
    pub url: Url,
    // The certificate's name in Cert Warden, which is tls_domain when it isn't set.
    pub cert_name: Option<String>,
    // The download API keys of the certificate and of its private key.
    pub cert_api_key: String,
    pub key_api_key: String,
}

impl CertWarden {
    pub fn new(url: Option<Url>, cert_name: Option<String>, cert_api_key: Option<String>, key_api_key: Option<String>) -> Result<Option<Self>, anyhow::Error> {
        let cert_name = cert_name.filter(|name| !name.is_empty());
        match (url, cert_api_key, key_api_key) {
            (None, None, None) if cert_name.is_none() => Ok(None),
            (None, _, _) => bail!("cert_warden_url must be set to use Cert Warden"),
            (_, None, _) => bail!("cert_warden_cert_api_key must be set to use Cert Warden"),
            (_, _, None) => bail!("cert_warden_key_api_key must be set to use Cert Warden"),
            (Some(url), Some(cert_api_key), Some(key_api_key)) => {
                if !matches!(url.scheme(), "http" | "https") || url.cannot_be_a_base() || url.host().is_none() {
                    bail!("cert_warden_url {url} must be an http(s) URL with a host");
                }
                Ok(Some(Self { url, cert_name, cert_api_key, key_api_key }))
            },
        }
    }
}
