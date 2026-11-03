#[cfg(feature = "server")]
use common::auth::IAuth;
use common::db::{branch::BranchId, onetomany::branchparents::Parent};
#[cfg(feature = "server")]
use dioxus::{fullstack::{extract::Extension, TypedHeader, headers::{Authorization, authorization::Bearer}}};
use dioxus::prelude::*;

#[cfg(feature = "server")]
use crate::{db::op::branch::{create_branch, delete_branch, get_branch_creator, rename_branch}, serverstate::{ServerAuth, ServerWebhooks}, webhooks::WebhookEvent};

#[post("/api/v1/branch",
    Extension(auth): Extension<ServerAuth>,
    Extension(mut db): Extension<toasty::Db>,
    Extension(webhooks): Extension<ServerWebhooks>,
    TypedHeader(bearer): TypedHeader<Authorization<Bearer>>
)]
pub(crate) async fn post_branch(name: String, working_parent: Parent) -> Result<BranchId, anyhow::Error> {
    let user = auth.authorize_create_branch(&bearer).await?;
    let branch_id = create_branch(&mut db, user.clone(), name, working_parent).await?;
    webhooks.send_branch_created(&mut db, &user, branch_id).await;
    Ok(branch_id)
}

#[patch("/api/v1/branch/name",
    Extension(auth): Extension<ServerAuth>,
    Extension(mut db): Extension<toasty::Db>,
    Extension(webhooks): Extension<ServerWebhooks>,
    TypedHeader(bearer): TypedHeader<Authorization<Bearer>>
)]
pub(crate) async fn patch_branch_name(branch_id: BranchId, name: String) -> Result<(), anyhow::Error> {
    let created_by = get_branch_creator(&mut db, &branch_id).await?;
    let user = auth.authorize_rename_branch(&bearer, created_by).await?;
    rename_branch(&mut db, branch_id, name).await?;
    webhooks.send_branch_renamed(&mut db, &user, branch_id).await;
    Ok(())
}

#[delete("/api/v1/branch/{branch_id}",
    Extension(auth): Extension<ServerAuth>,
    Extension(mut db): Extension<toasty::Db>,
    Extension(webhooks): Extension<ServerWebhooks>,
    TypedHeader(bearer): TypedHeader<Authorization<Bearer>>
)]
pub(crate) async fn delete_branch_route(branch_id: BranchId) -> Result<(), anyhow::Error> {
    let created_by = get_branch_creator(&mut db, &branch_id).await?;
    let user = auth.authorize_delete_branch(&bearer, created_by).await?;
    let branch_name = branch_id.get_full_branch_name(&mut db).await.ok();
    delete_branch(&mut db, branch_id).await?;
    webhooks.send(&user, WebhookEvent::BranchDeleted { branch_id, branch_name });
    Ok(())
}
