#[cfg(feature = "server")]
use common::auth::IAuth;
use common::db::{branch::BranchId, onetomany::branchparents::Parent};
#[cfg(feature = "server")]
use dioxus::{fullstack::{extract::Extension, TypedHeader, headers::{Authorization, authorization::Bearer}}};
use dioxus::prelude::*;

#[cfg(feature = "server")]
use crate::{db::op::branch::{create_branch, delete_branch, get_branch_creator, rename_branch}, events::events::Events, serverstate::ServerAuth};

#[post("/api/v1/branch",
    Extension(auth): Extension<ServerAuth>,
    Extension(mut db): Extension<toasty::Db>,
    Extension(events): Extension<Events>,
    TypedHeader(bearer): TypedHeader<Authorization<Bearer>>
)]
pub(crate) async fn post_branch(name: String, working_parent: Parent) -> Result<BranchId, anyhow::Error> {
    let user = auth.authorize_create_branch(&bearer).await?;
    create_branch(&mut db, &events, user.id, name, working_parent).await
}

#[patch("/api/v1/branch/name",
    Extension(auth): Extension<ServerAuth>,
    Extension(mut db): Extension<toasty::Db>,
    Extension(events): Extension<Events>,
    TypedHeader(bearer): TypedHeader<Authorization<Bearer>>
)]
pub(crate) async fn patch_branch_name(branch_id: BranchId, name: String) -> Result<(), anyhow::Error> {
    let created_by = get_branch_creator(&mut db, &branch_id).await?;
    let user = auth.authorize_rename_branch(&bearer, created_by).await?;
    rename_branch(&mut db, &events, user.id, branch_id, name).await?;
    Ok(())
}

#[delete("/api/v1/branch/{branch_id}",
    Extension(auth): Extension<ServerAuth>,
    Extension(mut db): Extension<toasty::Db>,
    Extension(events): Extension<Events>,
    TypedHeader(bearer): TypedHeader<Authorization<Bearer>>
)]
pub(crate) async fn delete_branch_route(branch_id: BranchId) -> Result<(), anyhow::Error> {
    let created_by = get_branch_creator(&mut db, &branch_id).await?;
    let user = auth.authorize_delete_branch(&bearer, created_by).await?;
    delete_branch(&mut db, &events, user.id, branch_id).await
}
