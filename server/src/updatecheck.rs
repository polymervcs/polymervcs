use std::{sync::Once, time::Duration};

use common::check_for_update;
use dioxus::prelude::*;
use semver::Version;

use crate::serverstate::ServerAuth;

const UPDATE_CHECK_INTERVAL: Duration = Duration::from_secs(60 * 60 * 24); //24 hours

// serve() is re-run on every hot-patch, so only ever start one checker.
static SPAWN: Once = Once::new();

pub(crate) fn spawn_update_check(auth: ServerAuth) {
    SPAWN.call_once(|| {
        tokio::spawn(async move {
            // Admins are emailed once per new version, not every day it stays available
            let mut notified: Option<Version> = None;
            loop {
                match check_for_update().await {
                    Ok(Some(latest)) if notified.as_ref() != Some(&latest) => {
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
    });
}
