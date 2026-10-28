use common::auth::{CLIENT_REFRESH_CHECK_INTERVAL, loginsession::LoginSession};
use dioxus::prelude::*;
use dioxus_sdk_time::use_interval;
use jiff::Timestamp;

use crate::{api::protected::refresh::post_refresh, uicomponents::hooks::{uselocalstorage::UseLocalStorage, uselocalstorageloginsession::set_bearer_headers}};

pub fn use_login_session_refresher(login_session: UseLocalStorage<LoginSession>) {
    use_interval(CLIENT_REFRESH_CHECK_INTERVAL, move |()| refresh_if_expiring(login_session));
}

pub async fn refresh_if_expiring(mut login_session: UseLocalStorage<LoginSession>) {
    let Some(session) = login_session.reload() else { return; };
    if session.expires_at - CLIENT_REFRESH_CHECK_INTERVAL > Timestamp::now() { return; }

    set_bearer_headers(Some(session.clone()));

    match post_refresh(session.refresh_token.clone()).await {
        Ok(refreshed) => {
            info!("Refreshed the access token");
            set_bearer_headers(Some(refreshed.clone()));
            login_session.set(Some(refreshed));
        },
        Err(err) => {
            if is_unauthorized(&err) {
                // Another tab may have used this refresh token first, leaving its newer session in storage
                if login_session.reload().is_some_and(|current| current.refresh_token != session.refresh_token) {
                    return;
                }
                error!("{err}");
                login_session.set(None);
            } else {
                warn!("Could not refresh the access token: {err}");
            }
        },
    }
}

fn is_unauthorized(err: &anyhow::Error) -> bool {
    matches!(err.downcast_ref::<ServerFnError>(), Some(ServerFnError::ServerError { code: 401, .. }))
        || err.downcast_ref::<HttpError>().is_some_and(|http_err| http_err.status == StatusCode::UNAUTHORIZED)
}
