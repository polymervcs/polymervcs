use axum::{debug_handler, response::IntoResponse, routing::post, Json, Router};
use common::{db::op::{self, branch::BranchArgs}, pvcserror::PVCSError};

use crate::auth::backend::AuthSession;

pub fn branch_router() -> Router<> {
    Router::new().route("/branch", post(post_branch))
}

#[debug_handler]
async fn post_branch(auth_session: AuthSession, Json(args): Json<BranchArgs>) -> Result<impl IntoResponse, PVCSError> {
    let db = auth_session.backend.db;
    
    op::branch::branch(&db.0, args)?;

    Ok(())
}
