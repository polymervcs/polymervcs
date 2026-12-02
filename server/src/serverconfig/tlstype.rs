use clap::ValueEnum;
use serde::{Deserialize, Serialize};

// Where the tls_domain certificate comes from. LetsEncryptStaging only checks that getting one works. Custom serves
// <tls_domain>.crt and <tls_domain>.key from the server's cert folder, such as the ones `tailscale cert` writes.
#[derive(Debug, Default, Clone, Copy, PartialEq, ValueEnum, Serialize, Deserialize)]
pub(crate) enum TLSType {
    #[default]
    LetsEncryptStaging,
    LetsEncryptProduction,
    Custom,
}
