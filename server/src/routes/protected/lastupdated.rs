use axum::{debug_handler, extract::State, response::IntoResponse, routing::get, Json, Router};
use axum_extra::TypedHeader;
use common::{db::op, pvcserror::PVCSError};
use headers::{authorization::Bearer, Authorization};

use crate::{routes::protected::user::user, AppState};

pub fn last_updated_router(state: AppState) -> Router<> {
    Router::new().route("/last-updated", get(get_last_updated)).with_state(state)
}

#[debug_handler]
async fn get_last_updated(
    //TypedHeader(Authorization(bearer)): TypedHeader<Authorization<Bearer>>,
    State(state): State<AppState>
) -> Result<impl IntoResponse, PVCSError> {
    //let _ = user(bearer.token()).await?;
    let mut db = state.db.clone();
    let last_updated = op::lastupdated::last_updated(&mut db).await?;

    Ok(Json(last_updated))
}
