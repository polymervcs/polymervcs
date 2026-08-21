use axum::{body::Bytes, extract::Extension, http::{header::{AUTHORIZATION, CONTENT_TYPE}, HeaderMap}, response::IntoResponse, routing::post, Router};
use common::{auth::IAuth, pvcserror::PVCSError};

use crate::serverstate::ServerState;

// Mounted directly at the server root (not under /api/v1) because
// `turso::sync::Builder`'s client hardcodes this path onto whatever remote
// url it's given - it isn't a Dioxus server function since it speaks raw
// protobuf rather than Dioxus's typed JSON wire format.
pub fn router() -> Router {
    Router::new().route("/pull-updates", post(pull_updates))
}

async fn pull_updates(Extension(state): Extension<ServerState>, headers: HeaderMap, body: Bytes) -> Result<impl IntoResponse, PVCSError> {
    let token = bearer_token(&headers).ok_or(PVCSError::SessionError)?;
    state.auth.authenticate(token).await
        .map_err(|err| PVCSError::CommandError(err.to_string()))?
        .ok_or(PVCSError::SessionError)?;

    let response = tokio::task::spawn_blocking(move || state.pull_updates.handle_pull_updates(&body))
        .await
        .map_err(|err| PVCSError::CommandError(err.to_string()))?
        .map_err(|err| PVCSError::CommandError(err.to_string()))?;

    Ok(([(CONTENT_TYPE, "application/protobuf")], response))
}

fn bearer_token(headers: &HeaderMap) -> Option<&str> {
    headers.get(AUTHORIZATION)?.to_str().ok()?.strip_prefix("Bearer ")
}
