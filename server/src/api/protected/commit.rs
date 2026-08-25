#[cfg(feature = "server")]
use common::auth::IAuth;
use common::db::commit::CommitId;
#[cfg(feature = "server")]
use dioxus::{fullstack::{extract::Extension, TypedHeader, headers::{Authorization, authorization::Bearer}}};
use dioxus::prelude::*;

use crate::db::op::commit::{CommitArgs, create_commit};
#[cfg(feature = "server")]
use crate::{db::op::commit::edit_commit_message, serverstate::ServerAuth};

#[post("/api/v1/commit",
    Extension(auth): Extension<ServerAuth>,
    Extension(mut db): Extension<toasty::Db>,
    authorization: TypedHeader<Authorization<Bearer>>
)]
pub(crate) async fn post_commit(commit_args: CommitArgs) -> Result<CommitId, anyhow::Error> {
    let user = auth.authorize_create_commit(authorization.token()).await?;
    Ok(create_commit(&mut db, user, commit_args).await?)
}

#[patch("/api/v1/commit/message",
    Extension(auth): Extension<ServerAuth>,
    Extension(mut db): Extension<toasty::Db>,
    authorization: TypedHeader<Authorization<Bearer>>
)]
pub(crate) async fn patch_commit_message(commit_id: CommitId, message: String) -> Result<(), anyhow::Error> {
    auth.authorize_edit_commit_message(authorization.token()).await?;
    Ok(edit_commit_message(&mut db, commit_id, message).await?)
}
