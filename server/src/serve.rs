use std::{sync::Arc, time::Duration};

use common::{current_dir, db_path};
use dioxus::{prelude::*, server::axum::{Extension, Router}};

use crate::{api, blobstorage::build_blob_storage, db::open_server_db, auth::Auth, pullupdates::PullUpdatesServer, serverconfig::serverconfig::ServerConfig, serverstate::ServerStateInner, uicomponents::app::App};

const CHECKPOINT_INTERVAL: Duration = Duration::from_secs(60);

pub(crate) async fn serve() -> Result<Router, anyhow::Error> {
    let current_dir = current_dir()?;
    let server_config = ServerConfig::new()?;

    let login = Auth::new(&current_dir, &server_config.login_type, &server_config.smtp, &server_config.base_url).await?;
    let db = open_server_db(&current_dir).await?;
    let pull_updates = PullUpdatesServer::new(&db_path(&current_dir))?;    
    let blob_storage = build_blob_storage(&current_dir, &server_config.s3).await?;

    let server_state = Arc::new(ServerStateInner {
        auth: login,
        db,
        blob_storage, 
        pull_updates,
        current_dir,
    });

    spawn_periodic_checkpoint(server_state.clone());

    let dioxus = dioxus::server::router(App)
        .merge(api::pullupdates::router())
        .layer(Extension(server_state));

    Ok(dioxus)
}

// PullUpdatesServer::new disables WAL auto-checkpoint on its connection so a
// pull-updates request never races a checkpoint mid-read; that means nothing
// else is checking the WAL back in, so something has to do it on a timer or
// it grows forever. Runs for the lifetime of the process.
fn spawn_periodic_checkpoint(state: Arc<ServerStateInner>) {
    tokio::spawn(async move {
        let mut interval = tokio::time::interval(CHECKPOINT_INTERVAL);
        loop {
            interval.tick().await;
            let state = state.clone();
            match tokio::task::spawn_blocking(move || state.pull_updates.checkpoint()).await {
                Ok(Ok(())) => {}
                Ok(Err(err)) => error!("WAL checkpoint failed: {err}"),
                Err(err) => error!("WAL checkpoint task panicked: {err}"),
            }
        }
    });
}
