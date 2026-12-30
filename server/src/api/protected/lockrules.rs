#[cfg(feature = "server")]
use common::auth::IAuth;
use common::db::{branch::BranchId, lockrule::{LockRuleDestination, LockRuleDetails, LockRuleId}};
#[cfg(feature = "server")]
use dioxus::{fullstack::{extract::Extension, TypedHeader, headers::{Authorization, authorization::Bearer}}};
use dioxus::prelude::*;

#[cfg(feature = "server")]
use crate::{db::op::lockrule::{create_lock_rules, delete_lock_rule, get_lock_rule_branches, get_lock_rules, update_lock_rule}, events::events::Events, serverstate::ServerAuth};

#[get("/api/v1/lockrules",
    Extension(auth): Extension<ServerAuth>,
    Extension(mut db): Extension<toasty::Db>,
    TypedHeader(bearer): TypedHeader<Authorization<Bearer>>
)]
pub(crate) async fn get_all_lock_rules() -> Result<Vec<LockRuleDetails>, anyhow::Error> {
    auth.authorize_list_lock_rules(&bearer).await?;
    get_lock_rules(&mut db).await
}

#[get("/api/v1/lockrules/branches",
    Extension(auth): Extension<ServerAuth>,
    Extension(mut db): Extension<toasty::Db>,
    TypedHeader(bearer): TypedHeader<Authorization<Bearer>>
)]
pub(crate) async fn get_all_lock_rule_branches() -> Result<Vec<LockRuleDestination>, anyhow::Error> {
    auth.authorize_edit_lock_rules(&bearer).await?;
    get_lock_rule_branches(&mut db).await
}

#[post("/api/v1/lockrules",
    Extension(auth): Extension<ServerAuth>,
    Extension(mut db): Extension<toasty::Db>,
    Extension(events): Extension<Events>,
    TypedHeader(bearer): TypedHeader<Authorization<Bearer>>
)]
pub(crate) async fn post_lock_rules(patterns: Vec<String>, destinations: Vec<BranchId>, excluded_branches: Vec<String>) -> Result<Vec<LockRuleId>, anyhow::Error> {
    let user = auth.authorize_edit_lock_rules(&bearer).await?;
    create_lock_rules(&mut db, &events, user.id, patterns, destinations, excluded_branches).await
}

#[patch("/api/v1/lockrules",
    Extension(auth): Extension<ServerAuth>,
    Extension(mut db): Extension<toasty::Db>,
    Extension(events): Extension<Events>,
    TypedHeader(bearer): TypedHeader<Authorization<Bearer>>
)]
pub(crate) async fn patch_lock_rule(lock_rule_id: LockRuleId, pattern: String, destinations: Vec<BranchId>, excluded_branches: Vec<String>) -> Result<(), anyhow::Error> {
    let user = auth.authorize_edit_lock_rules(&bearer).await?;
    update_lock_rule(&mut db, &events, user.id, lock_rule_id, pattern, destinations, excluded_branches).await
}

#[delete("/api/v1/lockrules/{lock_rule_id}",
    Extension(auth): Extension<ServerAuth>,
    Extension(mut db): Extension<toasty::Db>,
    Extension(events): Extension<Events>,
    TypedHeader(bearer): TypedHeader<Authorization<Bearer>>
)]
pub(crate) async fn delete_lock_rule_route(lock_rule_id: LockRuleId) -> Result<(), anyhow::Error> {
    let user = auth.authorize_edit_lock_rules(&bearer).await?;
    delete_lock_rule(&mut db, &events, user.id, lock_rule_id).await
}
