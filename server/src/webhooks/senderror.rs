use reqwest::StatusCode;

use crate::webhooks::publicresolver::OnlyPrivateAddresses;

/// Why an event didn't reach a webhook. It never has the webhook's URL, which can hold a token, so it can be logged.
#[derive(Debug, thiserror::Error)]
pub(crate) enum SendError {
    #[error("its address isn't valid: {0:#}")]
    InvalidUrl(anyhow::Error),
    #[error("its address is a private one, which the webhook_private_addresses setting doesn't allow")]
    PrivateAddress,
    #[error("it answered {0}")]
    Status(StatusCode),
    /// It couldn't be reached, or didn't answer in time.
    #[error("{0:#}")]
    Request(anyhow::Error),
}

impl SendError {
    /// Whether sending again soon could work.
    pub(crate) fn is_temporary(&self) -> bool {
        match self {
            Self::InvalidUrl(_) | Self::PrivateAddress => false,
            Self::Status(status) => status.is_server_error() || matches!(*status, StatusCode::REQUEST_TIMEOUT | StatusCode::TOO_MANY_REQUESTS),
            Self::Request(_) => true,
        }
    }
}

impl From<reqwest::Error> for SendError {
    fn from(err: reqwest::Error) -> Self {
        let err = anyhow::Error::from(err.without_url());
        if err.chain().any(|cause| cause.is::<OnlyPrivateAddresses>()) { Self::PrivateAddress } else { Self::Request(err) }
    }
}
