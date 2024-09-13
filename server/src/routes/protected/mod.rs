pub mod blobs;
pub mod branch;
pub mod commit;
pub mod createworkspace;
pub mod lastupdated;
pub mod user;

use axum::Router;
use blobs::blobs_router;
use branch::branch_router;
use commit::commit_router;
use common::pvcserror::PVCSError;
use createworkspace::create_workspace_router;
use lastupdated::last_updated_router;
use reqwest::{Error, StatusCode};
use user::user_router;

use crate::AppState;

pub fn protected_router(state: AppState) -> Router<> {
    Router::new()
        .merge(blobs_router(state.clone()))
        .merge(commit_router(state.clone()))
        .merge(create_workspace_router(state.clone()))
        .merge(branch_router(state.clone()))
        .merge(last_updated_router(state.clone()))
        .merge(user_router())
}

pub fn map_credentials_error(err: Error) -> PVCSError {
    if err.status() == Some(StatusCode::BAD_REQUEST) {
        PVCSError::UserCredentialsError
    } else {
        PVCSError::ReqwestError(err)
    }
}