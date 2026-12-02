use clap::ValueEnum;
use serde::{Deserialize, Serialize};

// Which Let's Encrypt server the tls_domain certificate comes from. Staging only checks that getting one works.
#[derive(Debug, Default, Clone, Copy, PartialEq, ValueEnum, Serialize, Deserialize)]
pub(crate) enum LetsEncrypt {
    #[default]
    Staging,
    Production,
}
