#[cfg(feature = "server")]
use common::auth::IAuth;
use common::auth::{webhook::{Webhook, WebhookId}, webhooksettings::WebhookSettings};
#[cfg(feature = "server")]
use dioxus::{fullstack::{extract::Extension, TypedHeader, headers::{Authorization, authorization::Bearer}}};
use dioxus::prelude::*;

#[cfg(feature = "server")]
use crate::serverstate::ServerAuth;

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
