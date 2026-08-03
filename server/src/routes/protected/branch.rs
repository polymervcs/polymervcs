use axum::{debug_handler, extract::State, response::IntoResponse, routing::post, Json, Router};
use axum_extra::TypedHeader;
use common::{db::{branch::{Branch, BranchId}, datetime::DateTime, onetomany::branchparents::{BranchParents, BranchParentsId, Parent}, op::branch::BranchArgs}, get_working_parent_branch_and_commit, pvcserror::PVCSError};
use headers::{authorization::Bearer, Authorization};

use crate::{routes::protected::user::user, AppState};

pub fn branch_router(state: AppState) -> Router<> {
    Router::new().route("/branch", post(post_branch)).with_state(state)
}

#[debug_handler]
async fn post_branch(TypedHeader(Authorization(bearer)): TypedHeader<Authorization<Bearer>>, State(state): State<AppState>, Json(args): Json<BranchArgs>) -> Result<impl IntoResponse, PVCSError> {
    //let _ = user(bearer.token()).await?;
    
    let db = &state.db;
    let db_r = db.r_transaction()?;

    let ((parent_branch, _), _)  = get_working_parent_branch_and_commit(&db_r, &args.working_parent)?;

    let None = Branch::get_child(&db_r, &parent_branch, &args.name)? else {
        return Err(PVCSError::BranchError(format!("A branch named {} is already a child branch of {}", &args.name, &parent_branch.name)));
    };
    
    let now = DateTime(jiff::Timestamp::now());
    let branch_id = BranchId::new(&now);

    let rw = db.rw_transaction()?;
    rw.insert(Branch {
        branch_id: branch_id.clone(),
        name: args.name,
        creation_time: now.clone(),
        user_id: args.user_id,
    })?;
    rw.insert(BranchParents {
        branch_branches_id: BranchParentsId::new(&now),
        branch_id: branch_id.clone(),
        parent: args.working_parent,
    })?;
    rw.commit()?;

    Ok(())
}
