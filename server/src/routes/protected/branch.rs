use axum::{debug_handler, extract::State, response::IntoResponse, routing::post, Json, Router};
use axum_extra::TypedHeader;
use common::{db::{branch::{Branch, BranchId}, datetime::DateTime, onetomany::branchparents::{BranchParents, BranchParentsId}, op::{branch::BranchArgs, lastupdated::touch_last_updated}}, get_working_parent_branch_and_commit, pvcserror::PVCSError};
use headers::{authorization::Bearer, Authorization};

use crate::{routes::protected::user::user, AppState};

pub fn branch_router(state: AppState) -> Router<> {
    Router::new().route("/branch", post(post_branch)).with_state(state)
}

#[debug_handler]
async fn post_branch(TypedHeader(Authorization(bearer)): TypedHeader<Authorization<Bearer>>, State(state): State<AppState>, Json(args): Json<BranchArgs>) -> Result<impl IntoResponse, PVCSError> {
    //let _ = user(bearer.token()).await?;

    let mut db = state.db.clone();

    let ((parent_branch, _), _)  = get_working_parent_branch_and_commit(&mut db, &args.working_parent).await?;

    let None = Branch::get_child(&mut db, &parent_branch, &args.name).await? else {
        return Err(PVCSError::BranchError(format!("A branch named {} is already a child branch of {}", &args.name, &parent_branch.name)));
    };

    let now = DateTime(jiff::Timestamp::now());
    let branch_id = BranchId::new(&now);

    let mut tx = db.transaction().await?;
    toasty::create!(Branch {
        branch_id: branch_id.clone(),
        name: args.name,
        creation_time: now.clone(),
        user_id: args.user_id,
    }).exec(&mut tx).await?;
    toasty::create!(BranchParents {
        branch_branches_id: BranchParentsId::new(&now),
        branch_id: branch_id.clone(),
        parent: args.working_parent,
    }).exec(&mut tx).await?;
    touch_last_updated(&mut tx).await?;
    tx.commit().await?;

    Ok(())
}
