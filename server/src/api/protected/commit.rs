#[cfg(feature = "server")]
use common::auth::IAuth;
use common::db::commit::CommitId;
#[cfg(feature = "server")]
use dioxus::{fullstack::{extract::Extension, TypedHeader, headers::{Authorization, authorization::Bearer}}};
use dioxus::prelude::*;

#[cfg(feature = "server")]
use crate::{db::op::commit::edit_commit_message, serverstate::ServerAuth};

#[patch("/api/v1/commit/message",
    Extension(auth): Extension<ServerAuth>,
    Extension(mut db): Extension<toasty::Db>,
    authorization: TypedHeader<Authorization<Bearer>>
)]
pub(crate) async fn patch_commit_message(commit_id: CommitId, message: String) -> Result<(), anyhow::Error> {
    auth.authenticate(authorization.token()).await?;
    edit_commit_message(&mut db, commit_id, message).await?;

    Ok(())
}
