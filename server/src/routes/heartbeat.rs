use axum::{debug_handler, response::IntoResponse, routing::get, Router};
use reqwest::StatusCode;

pub fn heartbeat_router() -> Router<> {
    Router::new().route("/heartbeat", get(get_heartbeat))
}

#[debug_handler]
async fn get_heartbeat() -> impl IntoResponse {
    StatusCode::OK
}
