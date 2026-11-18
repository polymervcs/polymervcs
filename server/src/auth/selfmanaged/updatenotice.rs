use std::sync::Arc;

use common::auth::{role::ROLE_ADMIN_ID, userrole::UserRole};
use dioxus::prelude::*;
use semver::Version;
use tokio::task::JoinSet;

use crate::auth::SelfManaged;

impl SelfManaged {
    pub(crate) async fn notify_admins_of_update(&self, latest: &Version) -> Result<(), anyhow::Error> {
        let Some(mailer) = &self.mailer else {
            warn!("SMTP is not configured, skipping update notice emails for {latest}");
            return Ok(());
        };
        let mut auth_db = self.auth_db.clone();
        let admins = UserRole::filter_by_role_id(&ROLE_ADMIN_ID)
            .select(UserRole::fields().user())
            .exec(&mut auth_db).await?;

        let mut sends = JoinSet::new();

        for admin in admins.into_iter().filter(|admin| admin.confirmed_at.is_some()) {
            let mailer = Arc::clone(mailer);
            let base_url = self.base_url.clone();
            let latest = latest.clone();
            sends.spawn(async move {
                let result = mailer.send_update_available(&admin.email, &base_url, &latest).await;
                (admin.email, result)
            });
        }

        let total = sends.len();
        let mut failed = 0;
        while let Some(joined) = sends.join_next().await {
            match joined {
                Ok((_, Ok(()))) => {},
                Ok((email, Err(err))) => {
                    error!("Could not send an update notice to {email}: {err:?}");
                    failed += 1;
                },
                Err(err) => {
                    error!("An update notice task failed: {err:?}");
                    failed += 1;
                },
            }
        }

        match failed {
            0 => Ok(()),
            _ => Err(anyhow::anyhow!("{failed} of {total} update notices could not be sent")),
        }
    }
}
