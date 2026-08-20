#[cfg(feature = "server")]
use dioxus::fullstack::axum_core::response::IntoResponse;

use dioxus::{fullstack::axum_core::response::Response, prelude::*};

#[get("/api/v1/heartbeat")]
pub(crate) async fn get_heartbeat() -> Result<Response, anyhow::Error>{
    Ok(StatusCode::OK.into_response())
}