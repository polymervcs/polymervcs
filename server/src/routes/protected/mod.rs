pub mod blobs;
pub mod commit;
pub mod createworkspace;

use axum::Router;
use blobs::blobs_router;
use commit::commit_router;
use createworkspace::create_workspace_router;

pub fn protected_router() -> Router<()> {
    Router::new()
        .merge(blobs_router())
        .merge(commit_router())
        .merge(create_workspace_router())
}