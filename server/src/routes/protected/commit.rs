use axum::{response::IntoResponse, routing::post, Router};
use axum_typed_multipart::TypedMultipart;
use common::{client::commit::CommitArgs, db::op};

use crate::{auth::backend::AuthSession, error::Error};

pub fn commit_router() -> Router<()> {
    Router::new().route("/commit", post(post_commit))
}

async fn post_commit(auth_session: AuthSession, data: TypedMultipart<CommitArgs> ) -> Result<impl IntoResponse, Error> {
    let db = auth_session.backend.db;
    op::commit::commit(&db.0, data.0)?;
}
