use common::{auth::IAuth, db::user::UserId};
#[cfg(feature="server")]
use dioxus::fullstack::{TypedHeader, headers::{Authorization, authorization::Bearer}};
use dioxus::{fullstack::extract::Extension, prelude::*};

use crate::serverstate::ServerState;

#[post("/api/v1/invite/?user_id", server_state: Extension<ServerState>, authorization: TypedHeader<Authorization<Bearer>>)]
pub(crate) async fn post_resend_invite(user_id: UserId) -> Result<(), anyhow::Error> {
    Ok(server_state.auth.resend_invite(authorization.token(), user_id).await?)
}