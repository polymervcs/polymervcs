use common::auth::{CLIENT_REFRESH_CHECK_INTERVAL, loginsession::LoginSession};
use dioxus::prelude::*;
use dioxus_sdk_time::use_timeout;
use jiff::Timestamp;

use crate::{api::protected::refresh::post_refresh, uicomponents::hooks::uselocalstorage::UseLocalStorage};

pub fn use_login_session_refresher(mut login_session: UseLocalStorage<LoginSession>) {
    use_timeout(CLIENT_REFRESH_CHECK_INTERVAL, move |()| async move {
        let Some(session) = login_session.reload() else { return; };
        if session.expires_at - CLIENT_REFRESH_CHECK_INTERVAL > Timestamp::now() { return; }
        
        match post_refresh(session.refresh_token).await {
            Ok(refreshed) => {
                info!("Refreshed the access token");
                login_session.set(Some(refreshed));
            },
            Err(err) => {
                if let Some(http_err) = err.downcast_ref::<HttpError>() && http_err.status == StatusCode::UNAUTHORIZED {
                    error!("{http_err}");
                    login_session.set(None);
                } else {
                    warn!("Could not refresh the access token: {err}");
                }
            },
        }
    });
}