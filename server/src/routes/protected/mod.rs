use axum::Router;
use createworkspace::create_workspace_router;

pub mod createworkspace;

pub fn protected_router() -> Router<()> {
    Router::new().merge(create_workspace_router())
}