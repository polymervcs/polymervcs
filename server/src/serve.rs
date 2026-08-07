use std::sync::Arc;

use common::current_dir;
use dioxus::{fullstack::routing::get, prelude::*, server::axum::{Extension, Router}};

use crate::{api::heartbeat::get_heartbeat, blobstorage::build_blob_storage, login::Login, serverconfig::serverconfig::ServerConfig, serverstate::ServerStateInner, uicomponents::app::App};

pub(crate) async fn serve() -> Result<Router, anyhow::Error> {
    let current_dir = current_dir()?;
    let server_config = ServerConfig::new()?;
    //let db = open_db(&current_dir).await?;

    let server_state = Arc::new(ServerStateInner {
        //db,
        blob_storage: build_blob_storage(&current_dir, &server_config.s3).await?,
        login: Login::new(&server_config.login_type).await?,
        current_dir,
    });

    let dioxus = dioxus::server::router(App)
        .route("/api/heartbeat", get(get_heartbeat))
        .layer(Extension(server_state));

    Ok(dioxus)
}