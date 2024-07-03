use axum::{response::IntoResponse, routing::post, Router};
use axum_typed_multipart::TypedMultipart;
use common::db::op::{self, branch::BranchArgs};

use crate::{auth::backend::AuthSession, error::Error, AppState};

pub fn branch_router() -> Router<AppState> {
    Router::new().route("/branch", post(post_branch))
}

async fn post_branch(auth_session: AuthSession, data: TypedMultipart<BranchArgs> ) -> Result<impl IntoResponse, Error> {
    let db = auth_session.backend.db;

    //FIXME
    Ok(op::branch::branch(&db.0, data.0).unwrap())
}
