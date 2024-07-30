use axum::{debug_handler, response::IntoResponse, routing::post, Json, Router};
use common::{db::op::{self, get_branch, get_parent_commit, merge::MergeArgs}, pvcserror::PVCSError};

use crate::auth::backend::AuthSession;

pub fn merge_router() -> Router<> {
    Router::new().route("/merge", post(post_merge))
}

#[debug_handler]
async fn post_merge(auth_session: AuthSession, Json(data): Json<MergeArgs>) -> Result<impl IntoResponse, PVCSError> {
    let db = &auth_session.backend.db.0;
    let blob_path = auth_session.backend.blob_path;
    let branch_name = &data.branch_name;

    let Some(branch) = get_branch(&db.r_transaction()?, &branch_name).unwrap() else {
        return Err(PVCSError::FindError(format!("Could not find brnach {}", &branch_name)));
    };

    let Some(parent_commit) = get_parent_commit(&db.r_transaction()?, &branch.branch_id).unwrap() else {
        return Err(PVCSError::FindError(format!("Could not find parent commit for branch {}", &branch_name)));
    };

    //FIXME
    Ok(op::merge::merge(&db, &blob_path, &parent_commit.commit_id, &branch_name).unwrap())
}
