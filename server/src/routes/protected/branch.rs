use axum::{debug_handler, extract::State, response::IntoResponse, routing::post, Json, Router};
use chrono::Utc;
use common::{db::{branch::{Branch, BranchId}, onetomany::branchparents::{BranchParents, BranchParentsId}, op::{branch::BranchArgs, get_child_branch, get_parent_commit}}, pvcserror::PVCSError};

use crate::AppState;

pub fn branch_router(state: AppState) -> Router<> {
    Router::new().route("/branch", post(post_branch)).with_state(state)
}

#[debug_handler]
async fn post_branch(State(state): State<AppState>, Json(args): Json<BranchArgs>) -> Result<impl IntoResponse, PVCSError> {
    let db = &state.db.0;
    let r = db.r_transaction()?;

    let Some(working_branch) = r.get().primary::<Branch>(&args.working_branch_id)? else {
        return Err(PVCSError::BranchError("Working Branch does not exist".to_owned()));
    };

    let None = get_child_branch(&r, &working_branch, &args.name)? else {
        return Err(PVCSError::BranchError(format!("A branch named {} is already a child branch of {}", &args.name, &working_branch.name)));
    };
    
    let now = Utc::now();
    let branch_id = BranchId::new(now);

    let rw = db.rw_transaction()?;
    rw.insert(Branch {
        branch_id: branch_id.clone(),
        name: args.name,
        creation_time: now,
    })?;
    if let Some(parent) = args.working_parent {
        rw.insert(BranchParents {
            branch_branches_id: BranchParentsId::new(now),
            branch_id: branch_id.clone(),
            parent,
        })?;
    }
    rw.commit()?;

    Ok(())
}
