use axum::{debug_handler, extract::State, response::IntoResponse, routing::get, Json, Router};
use common::{db::op, pvcserror::PVCSError};

use crate::AppState;

pub fn last_updated_router(state: AppState) -> Router<> {
    Router::new().route("/last-updated", get(get_last_updated)).with_state(state)
}

#[debug_handler]
async fn get_last_updated(State(state): State<AppState>) -> Result<impl IntoResponse, PVCSError> {
    let db = &state.db.0;
    let last_updated = op::lastupdated::last_updated(db).unwrap();

    Ok(Json(last_updated))
}
