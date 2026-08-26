#[cfg(feature = "server")]
use common::auth::IAuth;
use common::db::{branch::BranchId, onetomany::branchparents::Parent};
#[cfg(feature = "server")]
use dioxus::{fullstack::{extract::Extension, TypedHeader, headers::{Authorization, authorization::Bearer}}};
use dioxus::prelude::*;

#[cfg(feature = "server")]
use crate::{db::op::branch::{create_branch, delete_branch, rename_branch}, serverstate::ServerAuth};

#[post("/api/v1/branch",
    Extension(auth): Extension<ServerAuth>,
    Extension(mut db): Extension<toasty::Db>,
    authorization: TypedHeader<Authorization<Bearer>>
)]
pub(crate) async fn post_branch(name: String, working_parent: Parent) -> Result<BranchId, anyhow::Error> {
    let user = auth.authorize_create_branch(authorization.token()).await?;
    create_branch(&mut db, user, name, working_parent).await
}

#[patch("/api/v1/branch/name",
    Extension(auth): Extension<ServerAuth>,
    Extension(mut db): Extension<toasty::Db>,
    authorization: TypedHeader<Authorization<Bearer>>
)]
pub(crate) async fn patch_branch_name(branch_id: BranchId, name: String) -> Result<(), anyhow::Error> {
    auth.authorize_rename_branch(authorization.token()).await?;
    rename_branch(&mut db, branch_id, name).await?;
    Ok(())
}

#[delete("/api/v1/branch/{branch_id}",
    Extension(auth): Extension<ServerAuth>,
    Extension(mut db): Extension<toasty::Db>,
    authorization: TypedHeader<Authorization<Bearer>>
)]
pub(crate) async fn delete_branch_route(branch_id: BranchId) -> Result<(), anyhow::Error> {
    auth.authorize_delete_branch(authorization.token()).await?;
    delete_branch(&mut db, branch_id).await
}
