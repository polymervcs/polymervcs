use axum::{debug_handler, response::IntoResponse, routing::post, Router};
use axum_typed_multipart::TypedMultipart;
use common::db::op::{self, merge::MergeArgs};

use crate::{auth::backend::AuthSession, error::Error};

pub fn merge_router() -> Router<> {
    Router::new().route("/merge", post(post_merge))
}

#[debug_handler]
async fn post_merge(auth_session: AuthSession, data: TypedMultipart<MergeArgs>) -> Result<impl IntoResponse, Error> {
    let db = &auth_session.backend.db.0;
    let blob_path = auth_session.backend.blob_path;
    let branch_name = &data.0.branch_name;

    //FIXME
    Ok(op::merge::merge(&db, &blob_path, &branch_name).unwrap())
}
