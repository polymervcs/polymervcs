pub mod blobs;
pub mod branch;
pub mod commit;
pub mod createworkspace;
pub mod logout;
pub mod merge;

use axum::Router;
use blobs::blobs_router;
use branch::branch_router;
use commit::commit_router;
use createworkspace::create_workspace_router;
use logout::logout_router;
use merge::merge_router;

pub fn protected_router() -> Router<()> {
    Router::new()
        .merge(blobs_router())
        .merge(commit_router())
        .merge(create_workspace_router())
        .merge(branch_router())
        .merge(logout_router())
        .merge(merge_router())
}