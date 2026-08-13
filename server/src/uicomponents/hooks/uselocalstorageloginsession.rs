use common::auth::loginsession::LoginSession;
use dioxus::fullstack::{HeaderMap, headers::{Authorization, Header, authorization::Bearer}, set_request_headers};
use dioxus::prelude::*;

use crate::uicomponents::hooks::uselocalstorage::{UseLocalStorage, use_local_storage};

pub fn use_login_session_context() -> UseLocalStorage<LoginSession> {
    let login_session: UseLocalStorage<LoginSession> = use_local_storage("login_session".to_string(), None);

    use_context_provider(|| login_session);

    use_effect(move || {
        set_bearer_headers(login_session.get())
    });

    login_session
}

pub fn use_local_storage_login_session() -> UseLocalStorage<LoginSession> {
    use_context()
}

pub fn set_bearer_headers(login_session: Option<LoginSession>) {
    let headers = match login_session {
        Some(login_session) => bearer_headers(&login_session.access_token),
        None => HeaderMap::new(),
    };
    set_request_headers(headers);
}

fn bearer_headers(access_token: &str) -> HeaderMap {
    let mut headers = HeaderMap::new();

    let Ok(authorization) = Authorization::bearer(access_token) else {
        error!("The access token cannot be sent as a bearer token");
        return headers;
    };

    let mut values = Vec::new();
    authorization.encode(&mut values);

    for value in values {
        headers.append(Authorization::<Bearer>::name(), value);
    }

    headers
}
