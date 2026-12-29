#[cfg(feature = "server")]
use common::auth::IAuth;
use common::auth::{webhook::{Webhook, WebhookId}, webhooksettings::WebhookSettings, webhooktestresult::WebhookTestResult};
#[cfg(feature = "server")]
use dioxus::{fullstack::{extract::Extension, TypedHeader, headers::{Authorization, authorization::Bearer}}};
use dioxus::prelude::*;

#[cfg(feature = "server")]
use crate::{events::{event::Event, testdetails::TestDetails}, serverstate::{ServerAuth, ServerWebhookSender}};

#[get("/api/v1/webhooks", Extension(auth): Extension<ServerAuth>, TypedHeader(bearer): TypedHeader<Authorization<Bearer>>)]
pub(crate) async fn get_all_webhooks() -> Result<Vec<Webhook>, anyhow::Error> {
    auth.get_all_webhooks(&bearer).await
}

#[post("/api/v1/webhooks", Extension(auth): Extension<ServerAuth>, TypedHeader(bearer): TypedHeader<Authorization<Bearer>>)]
pub(crate) async fn post_webhook(settings: WebhookSettings) -> Result<Webhook, anyhow::Error> {
    auth.create_webhook(&bearer, settings).await
}

#[patch("/api/v1/webhooks", Extension(auth): Extension<ServerAuth>, TypedHeader(bearer): TypedHeader<Authorization<Bearer>>)]
pub(crate) async fn patch_webhook(webhook_id: WebhookId, settings: WebhookSettings) -> Result<Webhook, anyhow::Error> {
    auth.update_webhook(&bearer, webhook_id, settings).await
}

#[delete("/api/v1/webhooks/{webhook_id}", Extension(auth): Extension<ServerAuth>, TypedHeader(bearer): TypedHeader<Authorization<Bearer>>)]
pub(crate) async fn delete_webhook(webhook_id: WebhookId) -> Result<(), anyhow::Error> {
    auth.delete_webhook(&bearer, webhook_id).await
}

#[post("/api/v1/webhooks/test",
    Extension(auth): Extension<ServerAuth>,
    Extension(sender): Extension<ServerWebhookSender>,
    TypedHeader(bearer): TypedHeader<Authorization<Bearer>>
)]
pub(crate) async fn post_test_webhook(webhook_id: WebhookId) -> Result<WebhookTestResult, anyhow::Error> {
    let (user, webhook) = auth.authorize_test_webhook(&bearer, webhook_id).await?;
    let Some(sender) = sender else {
        return Err(HttpError::new(StatusCode::SERVICE_UNAVAILABLE, "This server can't send to webhooks. Its log says why.").into());
    };

    let event = Event::new(None, Some(user.id), TestDetails::Test {});
    Ok(match sender.send_once(&webhook, &event).await {
        Ok(status) => WebhookTestResult::Received { answer: status.to_string() },
        Err(err) => WebhookTestResult::Failed { reason: err.to_string() },
    })
}
