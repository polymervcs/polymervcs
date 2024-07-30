use axum::{response::IntoResponse, routing::post, Router};
use axum_typed_multipart::TypedMultipart;
use common::{db::op::{self, commit::CommitArgs}, pvcserror::PVCSError};

use crate::auth::backend::AuthSession;

pub fn commit_router() -> Router<> {
    Router::new().route("/commit", post(post_commit))
}

async fn post_commit(auth_session: AuthSession, data: TypedMultipart<CommitArgs> ) -> Result<impl IntoResponse, PVCSError> {
    let db = auth_session.backend.db;

    //FIXME
    Ok(op::commit::commit(&db.0, &auth_session.backend.blob_path, data.0).unwrap())
}
