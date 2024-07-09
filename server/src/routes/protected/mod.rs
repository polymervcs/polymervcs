pub mod blobs;
pub mod branch;
pub mod commit;
pub mod createworkspace;
pub mod lastupdated;
pub mod merge;

use axum::Router;
use blobs::blobs_router;
use branch::branch_router;
use commit::commit_router;
use createworkspace::create_workspace_router;
use lastupdated::last_updated_router;
use merge::merge_router;

pub fn protected_router() -> Router<()> {
    Router::new()
        .merge(blobs_router())
        .merge(commit_router())
        .merge(create_workspace_router())
        .merge(branch_router())
        .merge(last_updated_router())
        .merge(merge_router())
}