use dioxus::fullstack::{StatusCode, response::IntoResponse};

pub(crate) async fn get_heartbeat() -> impl IntoResponse {
    StatusCode::OK
}
