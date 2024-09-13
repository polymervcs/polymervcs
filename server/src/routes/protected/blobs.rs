use axum::{extract::Request, http::StatusCode, middleware::{self, Next}, response::Response, Router};
use axum_extra::TypedHeader;
use headers::{authorization::Bearer, Authorization};
use tower_http::services::ServeDir;

use crate::AppState;

use super::user::user;

pub fn blobs_router(state: AppState) -> Router<> {
    Router::new().nest_service("/blobs", ServeDir::new(state.blobs_path))
        .layer(middleware::from_fn(auth_middleware))
}

async fn auth_middleware(TypedHeader(Authorization(bearer)): TypedHeader<Authorization<Bearer>>, request: Request, next: Next,) -> Result<Response, StatusCode> {
    match user(bearer.token()).await {
        Ok(_) => Ok(next.run(request).await),
        Err(_) =>  Err(StatusCode::UNAUTHORIZED),
    }
}