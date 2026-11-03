use common::{current_dir};
use dioxus::{prelude::*, server::axum::{Extension, Router}};
use tower_http::compression::CompressionLayer;

use crate::{auth::Auth, blobstorage::build_blob_storage, db::open_server_db, serverconfig::serverconfig::ServerConfig, uicomponents::app::App, webhooks::Webhooks};

pub(crate) async fn serve() -> Result<Router, anyhow::Error> {
    let current_dir = current_dir()?;
    let server_config = ServerConfig::new()?;

    let auth = Auth::new(&current_dir, &server_config.login_type, &server_config.smtp, &server_config.base_url).await?;
    let db = open_server_db(&current_dir).await?;
    let blob_storage = build_blob_storage(&current_dir, &server_config.s3).await?;
    let webhooks = Webhooks::new(&current_dir, server_config.base_url).await?;

    let dioxus = dioxus::server::router(App)
        .layer(Extension(auth))
        .layer(Extension(db))
        .layer(Extension(blob_storage))
        .layer(Extension(webhooks))
        .layer(Extension(current_dir))
        .layer(CompressionLayer::new());

    Ok(dioxus)
}