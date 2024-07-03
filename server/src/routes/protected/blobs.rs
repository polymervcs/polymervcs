use axum::Router;
use tower_http::services::ServeDir;

use crate::AppState;

pub fn blobs_router() -> Router<AppState> {
    let blobs_dir = std::env::current_dir().unwrap().join("blobs");
    Router::new().nest_service("/blobs", ServeDir::new(&blobs_dir))
}
