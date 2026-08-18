use std::sync::Arc;

use common::{current_dir};
use dioxus::{fullstack::routing::get, prelude::*, server::axum::{Extension, Router}};

use crate::{api::heartbeat::get_heartbeat, blobstorage::build_blob_storage, db::open_server_db, auth::Auth, serverconfig::serverconfig::ServerConfig, serverstate::ServerStateInner, uicomponents::app::App};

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
        .route("/api/v1/heartbeat", get(get_heartbeat))
        .layer(Extension(server_state));

    Ok(dioxus)
}