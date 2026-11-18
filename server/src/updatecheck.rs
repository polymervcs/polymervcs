use std::time::Duration;

use common::check_for_update;
use dioxus::prelude::*;
use semver::Version;
use tokio::sync::watch;

use crate::serverstate::ServerAuth;

const UPDATE_CHECK_INTERVAL: Duration = Duration::from_secs(60 * 60 * 24); //24 hours

// Runs for the life of the process, so restarts don't email admins again. `auth` follows each restart's auth.
pub(crate) fn spawn_update_check(auth: watch::Receiver<ServerAuth>) {
    tokio::spawn(async move {
        // Admins are emailed once per new version, not every day it stays available
        let mut notified: Option<Version> = None;
        loop {
            match check_for_update().await {
                Ok(Some(latest)) if notified.as_ref() != Some(&latest) => {
                    let auth = auth.borrow().clone();
                    match auth.notify_admins_of_update(&latest).await {
                        Ok(()) => notified = Some(latest),
                        Err(err) => error!("Failed to notify admins of update {latest}: {err:?}"),
                    }
                },
                Ok(_) => {},
                Err(err) => error!("Failed to check for updates: {err:?}"),
            }
            tokio::time::sleep(UPDATE_CHECK_INTERVAL).await;
        }
    });
}
