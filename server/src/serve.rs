use std::sync::Arc;

use common::{current_dir};
use dioxus::{prelude::*, server::axum::{Extension, Router}};
use tower_http::compression::CompressionLayer;

use crate::{blobstorage::build_blob_storage, db::open_server_db, auth::Auth, serverconfig::serverconfig::ServerConfig, serverstate::ServerStateInner, uicomponents::app::App};

pub(crate) async fn serve() -> Result<Router, anyhow::Error> {
    let current_dir = current_dir()?;
    let server_config = ServerConfig::new()?;

    let login = Auth::new(&current_dir, &server_config.login_type, &server_config.smtp, &server_config.base_url).await?;

    let server_state = Arc::new(ServerStateInner {
        auth: login,
        db: open_server_db(&current_dir).await?,
        blob_storage: build_blob_storage(&current_dir, &server_config.s3).await?,
        current_dir,
    });

    let dioxus = dioxus::server::router(App)
        .layer(Extension(server_state))
        .layer(CompressionLayer::new());

    Ok(dioxus)
}