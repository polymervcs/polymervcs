use axum::Router;
use tower_http::services::ServeDir;

use crate::AppState;

pub fn blobs_router(state: AppState) -> Router<> {
    Router::new().nest_service("/blobs", ServeDir::new(state.blobs_path))
}
