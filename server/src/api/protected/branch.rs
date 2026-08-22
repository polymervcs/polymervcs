#[cfg(feature = "server")]
use common::auth::IAuth;
use common::db::branch::BranchId;
#[cfg(feature = "server")]
use dioxus::{fullstack::{extract::Extension, TypedHeader, headers::{Authorization, authorization::Bearer}}};
use dioxus::prelude::*;

#[cfg(feature = "server")]
use crate::{db::op::branch::rename_branch, serverstate::ServerAuth};

#[patch("/api/v1/branch/name",
    Extension(auth): Extension<ServerAuth>,
    Extension(mut db): Extension<toasty::Db>,
    authorization: TypedHeader<Authorization<Bearer>>
)]
pub(crate) async fn patch_branch_name(branch_id: BranchId, name: String) -> Result<(), anyhow::Error> {
    auth.authenticate(authorization.token()).await?;
    rename_branch(&mut db, branch_id, name).await?;
    Ok(())
}
