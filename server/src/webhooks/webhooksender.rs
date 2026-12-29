use std::time::Duration;

use backon::{ExponentialBuilder, Retryable};
use common::auth::webhook::Webhook;
use dioxus::prelude::*;
use reqwest::{Client, StatusCode, redirect::Policy};
use serde::Serialize;
use url::Url;

use crate::{events::event::Event, webhooks::{privateaddress::has_private_host, publicresolver::PublicResolver, senderror::SendError}};

const TIMEOUT: Duration = Duration::from_secs(10);
// Three tries, the second 5 seconds after the first fails and the third 25 seconds after that, so an endpoint that's
// restarting still gets the event
const RETRIES: ExponentialBuilder = ExponentialBuilder::new()
    .with_min_delay(Duration::from_secs(5))
    .with_factor(5.0)
    .with_max_times(2);

/// Sends events to webhooks.
#[derive(Debug)]
pub(crate) struct WebhookSender {
    client: Client,
    private_addresses: bool,
    timeout: Duration,
    retries: ExponentialBuilder,
}

impl WebhookSender {
    /// `private_addresses` is whether webhooks can be on this machine or a private network.
    pub(crate) fn new(private_addresses: bool) -> Result<Self, reqwest::Error> {
        // A redirect or a proxy could lead to a private address
        let mut client = Client::builder().redirect(Policy::none()).no_proxy();
        if !private_addresses {
            client = client.dns_resolver(PublicResolver);
        }
        Ok(Self { client: client.build()?, private_addresses, timeout: TIMEOUT, retries: RETRIES })
    }

    /// Sends `event` to `webhook`, trying again if it fails in a way that could be temporary.
    pub(crate) async fn send(&self, webhook: &Webhook, event: &Event) -> Result<(), SendError> {
        let url = self.check_url(webhook)?;
        (|| self.post(&url, event))
            .retry(self.retries)
            .when(SendError::is_temporary)
            .notify(|err, delay| info!("Sending the {} event {} to the {} webhook again in {delay:?}: {err}", event.details.event_type(), event.id, webhook.name))
            .await?;
        Ok(())
    }

    /// Sends `event` to `webhook` with only one try, for someone who's waiting to see how it answers.
    pub(crate) async fn send_once<D: Serialize>(&self, webhook: &Webhook, event: &Event<D>) -> Result<StatusCode, SendError> {
        self.post(&self.check_url(webhook)?, event).await
    }

    // Where to send `webhook`'s events, if that's allowed
    fn check_url(&self, webhook: &Webhook) -> Result<Url, SendError> {
        let url = webhook.url.to_url().map_err(SendError::InvalidUrl)?;
        // IP addresses aren't looked up, so the resolver never sees them
        if !self.private_addresses && has_private_host(&url) {
            return Err(SendError::PrivateAddress);
        }
        Ok(url)
    }

    async fn post<D: Serialize>(&self, url: &Url, event: &Event<D>) -> Result<StatusCode, SendError> {
        let status = self.client.post(url.clone()).timeout(self.timeout).json(event).send().await?.status();
        if status.is_success() { Ok(status) } else { Err(SendError::Status(status)) }
    }
}

#[cfg(test)]
#[path = "../../../test/server/unit/webhooks/webhooksender.rs"]
mod tests;
