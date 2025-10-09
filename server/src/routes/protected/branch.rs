use axum::{debug_handler, extract::State, response::IntoResponse, routing::post, Json, Router};
use axum_extra::TypedHeader;
use common::{db::{branch::{Branch, BranchId}, datetime::DateTime, onetomany::branchparents::{BranchParents, BranchParentsId}, op::branch::BranchArgs}, pvcserror::PVCSError};
use headers::{authorization::Bearer, Authorization};

use crate::{routes::protected::user::user, AppState};

pub fn branch_router(state: AppState) -> Router<> {
    Router::new().route("/branch", post(post_branch)).with_state(state)
}

#[debug_handler]
async fn post_branch(TypedHeader(Authorization(bearer)): TypedHeader<Authorization<Bearer>>, State(state): State<AppState>, Json(args): Json<BranchArgs>) -> Result<impl IntoResponse, PVCSError> {
    let _ = user(bearer.token()).await?;
    
    let db = &state.db;
    let r = db.r_transaction()?;

    // let Some(working_branch) = r.get().primary::<Branch>(&args.working_branch_id)? else {
    //     return Err(PVCSError::BranchError("Working Branch does not exist".to_owned()));
    // };

    // let None = Branch::get_child(&r, &working_branch, &args.name)? else {
    //     return Err(PVCSError::BranchError(format!("A branch named {} is already a child branch of {}", &args.name, &working_branch.name)));
    // };
    
    // let now = DateTime(chrono::Utc::now());
    // let branch_id = BranchId::new(&now);

    // let rw = db.rw_transaction()?;
    // rw.insert(Branch {
    //     branch_id: branch_id.clone(),
    //     name: args.name,
    //     creation_time: now.clone(),
    //     user_id: args.user_id,
    // })?;
    // if let Some(parent) = args.working_parent {
    //     rw.insert(BranchParents {
    //         branch_branches_id: BranchParentsId::new(&now),
    //         branch_id: branch_id.clone(),
    //         parent,
    //     })?;
    // }
    // rw.commit()?;

    Ok(())
}
