#[cfg(feature = "server")]
use std::collections::HashSet;

#[cfg(feature = "server")]
use common::auth::IAuth;
use common::{db::{commit::CommitId, lock::{Lock, LockDisplayData, LockId}, onetomany::branchparents::Parent, workspaceid::WorkspaceId}, paths::RepoPath};
#[cfg(feature = "server")]
use dioxus::{fullstack::{extract::Extension, TypedHeader, headers::{Authorization, authorization::Bearer}}};
use dioxus::prelude::*;

#[cfg(feature = "server")]
use crate::{db::op::lock::{get_lock_owners, get_locks, lock_files, release_locks}, events::events::Events, serverstate::ServerAuth};

#[get("/api/v1/locks",
    Extension(auth): Extension<ServerAuth>,
    Extension(mut db): Extension<toasty::Db>,
    TypedHeader(bearer): TypedHeader<Authorization<Bearer>>
)]
pub(crate) async fn get_all_locks() -> Result<Vec<Lock>, anyhow::Error> {
    auth.authorize_list_locks(&bearer).await?;
    get_locks(&mut db).await
}

#[get("/api/v1/locks/details",
    Extension(auth): Extension<ServerAuth>,
    Extension(mut db): Extension<toasty::Db>,
    TypedHeader(bearer): TypedHeader<Authorization<Bearer>>
)]
pub(crate) async fn get_all_lock_details() -> Result<Vec<LockDisplayData>, anyhow::Error> {
    auth.authorize_list_locks(&bearer).await?;
    LockDisplayData::get_all(&mut db).await
}

#[post("/api/v1/locks",
    Extension(auth): Extension<ServerAuth>,
    Extension(mut db): Extension<toasty::Db>,
    Extension(events): Extension<Events>,
    TypedHeader(bearer): TypedHeader<Authorization<Bearer>>
)]
pub(crate) async fn post_locks(paths: Vec<RepoPath>, working_parent: Parent, merge_from: Option<CommitId>, workspace_id: WorkspaceId) -> Result<Vec<LockId>, anyhow::Error> {
    let user = auth.authorize_create_lock(&bearer).await?;
    lock_files(&mut db, &events, user.id, workspace_id, working_parent, merge_from, paths).await
}

#[post("/api/v1/locks/release",
    Extension(auth): Extension<ServerAuth>,
    Extension(mut db): Extension<toasty::Db>,
    Extension(events): Extension<Events>,
    TypedHeader(bearer): TypedHeader<Authorization<Bearer>>
)]
pub(crate) async fn post_release_locks(lock_ids: Vec<LockId>) -> Result<(), anyhow::Error> {
    release(&auth, &mut db, &events, &bearer, lock_ids, false).await
}

#[post("/api/v1/locks/remove",
    Extension(auth): Extension<ServerAuth>,
    Extension(mut db): Extension<toasty::Db>,
    Extension(events): Extension<Events>,
    TypedHeader(bearer): TypedHeader<Authorization<Bearer>>
)]
pub(crate) async fn post_remove_locks(lock_ids: Vec<LockId>) -> Result<(), anyhow::Error> {
    release(&auth, &mut db, &events, &bearer, lock_ids, true).await
}

#[cfg(feature = "server")]
async fn release(auth: &ServerAuth, db: &mut toasty::Db, events: &Events, bearer: &Authorization<Bearer>, lock_ids: Vec<LockId>, remove: bool) -> Result<(), anyhow::Error> {
    let owners = get_lock_owners(db, &lock_ids).await?;
    // Authorized once for each owner, always as the same user
    let mut user = None;
    for owner in owners.values().collect::<HashSet<_>>() {
        user = Some(auth.authorize_release_lock(bearer, Some(*owner)).await?);
    }
    let Some(user) = user else {
        return Err(HttpError::new(StatusCode::BAD_REQUEST, "Choose at least one lock to release").into());
    };
    release_locks(db, events, user.id, owners, remove).await
}
