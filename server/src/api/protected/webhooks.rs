#[cfg(feature = "server")]
use common::auth::IAuth;
#[cfg(feature = "server")]
use dioxus::{fullstack::{extract::Extension, TypedHeader, headers::{Authorization, authorization::Bearer}}};
use dioxus::prelude::*;
use serde::{Deserialize, Serialize};

#[cfg(feature = "server")]
use crate::serverstate::{ServerAuth, ServerWebhooks};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct WebhookEventUrl {
    pub path: String,
    pub url: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub(crate) struct WebhookUrls {
    pub base: String,
    pub events: Vec<WebhookEventUrl>,
}

#[get("/api/v1/webhooks/urls",
    Extension(auth): Extension<ServerAuth>,
    Extension(webhooks): Extension<ServerWebhooks>,
    TypedHeader(bearer): TypedHeader<Authorization<Bearer>>
)]
pub(crate) async fn get_webhook_urls() -> Result<WebhookUrls, anyhow::Error> {
    auth.authorize_edit_webhooks(&bearer).await?;
    webhooks.urls()
}

#[post("/api/v1/webhooks/secret/rotate",
    Extension(auth): Extension<ServerAuth>,
    Extension(webhooks): Extension<ServerWebhooks>,
    TypedHeader(bearer): TypedHeader<Authorization<Bearer>>
)]
pub(crate) async fn post_rotate_webhook_secret() -> Result<String, anyhow::Error> {
    auth.authorize_edit_webhooks(&bearer).await?;
    webhooks.rotate_secret().await
}
