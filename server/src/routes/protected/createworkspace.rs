use axum::{debug_handler, routing::get, Router};

use crate::{auth::backend::AuthSession, error::Error};

pub fn create_workspace_router() -> Router<()> {
    Router::new().route("/createworkspace", get(create_workspace))
}

#[debug_handler]
async fn create_workspace(auth_session: AuthSession) -> Result<(), Error> {
    let db = auth_session.backend.db;


    Ok(())   
}
