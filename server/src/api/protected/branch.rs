#[cfg(feature = "server")]
use common::auth::IAuth;
use common::db::branch::BranchId;
#[cfg(feature = "server")]
use dioxus::{fullstack::{extract::Extension, TypedHeader, headers::{Authorization, authorization::Bearer}}};
use dioxus::prelude::*;

#[cfg(feature = "server")]
use crate::{db::op::branch::rename_branch, serverstate::ServerState};

#[patch("/api/v1/branch/name", server_state: Extension<ServerState>, authorization: TypedHeader<Authorization<Bearer>>)]
pub(crate) async fn patch_branch_name(branch_id: BranchId, name: String) -> Result<(), anyhow::Error> {
    server_state.auth.authenticate(authorization.token()).await?.or_unauthorized("Not signed in")?;

    let mut db = server_state.db.clone();
    rename_branch(&mut db, branch_id, name).await?;

    Ok(())
}
