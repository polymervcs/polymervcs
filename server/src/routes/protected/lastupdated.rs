use axum::{debug_handler, response::IntoResponse, routing::get, Json, Router};
use common::db::op;

use crate::{auth::backend::AuthSession, error::Error};

pub fn last_updated_router() -> Router<> {
    Router::new().route("/last-updated", get(get_last_updated))
}

#[debug_handler]
async fn get_last_updated(auth_session: AuthSession) -> Result<impl IntoResponse, Error> {
    let db_path = auth_session.backend.db_path;
    let last_updated = op::lastupdated::last_updated(&db_path).unwrap();

    Ok(Json(last_updated))
}
