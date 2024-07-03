use axum::{debug_handler, response::IntoResponse, routing::post, Router};
use axum_typed_multipart::TypedMultipart;
use common::db::op::{self, merge::MergeArgs};

use crate::{auth::backend::AuthSession, error::Error, AppState};

pub fn merge_router() -> Router<AppState> {
    Router::new().route("/merge", post(post_merge))
}

#[debug_handler]
async fn post_merge(auth_session: AuthSession, data: TypedMultipart<MergeArgs> ) -> Result<impl IntoResponse, Error> {
    let db = auth_session.backend.db;
    let blob_path = auth_session.backend.blob_path;

    //FIXME
    Ok(op::merge::merge(&db.0, &blob_path, &data.0.branch_name).unwrap())
}
