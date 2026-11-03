#[cfg(feature = "server")]
use std::path::PathBuf;

#[cfg(feature = "server")]
use common::auth::IAuth;
#[cfg(feature = "server")]
use common::db::blob::BlobId;
use common::db::commit::CommitId;
#[cfg(feature = "server")]
use dioxus::{fullstack::{extract::Extension, TypedHeader, headers::{Authorization, authorization::Bearer}}};
use dioxus::{fullstack::ChunkedByteStream, prelude::*};

#[cfg(feature = "server")]
use crate::{blobstorage::BlobStorage, db::op::commit::{create_commit, delete_commit, edit_commit_message, from_stream, get_commit_creator, read_meta}, serverstate::{ServerAuth, ServerBlobStorage, ServerWebhooks}, webhooks::WebhookEvent};

#[post("/api/v1/commit",
    Extension(auth): Extension<ServerAuth>,
    Extension(mut db): Extension<toasty::Db>,
    Extension(blob_storage): Extension<ServerBlobStorage>,
    Extension(current_dir): Extension<PathBuf>,
    Extension(webhooks): Extension<ServerWebhooks>,
    TypedHeader(bearer): TypedHeader<Authorization<Bearer>>
)]
pub(crate) async fn post_commit(mut commit_stream: ChunkedByteStream) -> Result<CommitId, anyhow::Error> {
    info!("check if user is authorized");

    let user = match auth.authorize_create_commit(&bearer).await {
        Ok(user) => user,
        Err(err) => {
            error!("{err}");
            return Err(err);
        }
    };

    info!("commit user is authorized");

    let meta = read_meta(&mut commit_stream).await.inspect_err(|err| error!("{err}"))?;

    if meta.merge.is_some() {
        auth.authorize_commit_merge(&bearer).await.inspect_err(|err| error!("{err}"))?;
    }

    let commit_args = from_stream(&mut commit_stream, meta).await.inspect_err(|err| error!("{err}"))?;

    let mut written_blob_ids = Vec::new();
    for new_blob in &commit_args.new_blobs {
        match blob_storage.write_blob(&current_dir, new_blob).await {
            Ok(true) => written_blob_ids.push(new_blob.blob_id),
            Ok(false) => {},
            Err(err) => {
                error!("{err}");
                rollback_blobs(&blob_storage, &current_dir, &written_blob_ids).await;
                return Err(err);
            }
        }
    }

    match create_commit(&mut db, user.clone(), commit_args).await {
        Ok(commit_id) => {
            webhooks.send_commit_created(&mut db, &user, commit_id).await;
            Ok(commit_id)
        },
        Err(err) => {
            error!("{err}");
            rollback_blobs(&blob_storage, &current_dir, &written_blob_ids).await;
            Err(err)
        }
    }
}

#[cfg(feature = "server")]
async fn rollback_blobs(blob_storage: &BlobStorage, current_dir: &PathBuf, blob_ids: &[BlobId]) {
    for blob_id in blob_ids {
        if let Err(err) = blob_storage.delete_blob(current_dir, blob_id).await {
            error!("Failed to roll back blob {blob_id:?} after a failed commit: {err}");
        }
    }
}

#[patch("/api/v1/commit/message",
    Extension(auth): Extension<ServerAuth>,
    Extension(mut db): Extension<toasty::Db>,
    Extension(webhooks): Extension<ServerWebhooks>,
    TypedHeader(bearer): TypedHeader<Authorization<Bearer>>
)]
pub(crate) async fn patch_commit_message(commit_id: CommitId, message: String) -> Result<(), anyhow::Error> {
    let created_by = get_commit_creator(&mut db, &commit_id).await?;
    let user = auth.authorize_edit_commit_message(&bearer, created_by).await?;
    edit_commit_message(&mut db, commit_id, message.clone()).await?;
    webhooks.send(&user, WebhookEvent::CommitMessageEdited { commit_id, message });
    Ok(())
}

#[delete("/api/v1/commit/{commit_id}",
    Extension(auth): Extension<ServerAuth>,
    Extension(mut db): Extension<toasty::Db>,
    Extension(webhooks): Extension<ServerWebhooks>,
    TypedHeader(bearer): TypedHeader<Authorization<Bearer>>
)]
pub(crate) async fn delete_commit_route(commit_id: CommitId) -> Result<(), anyhow::Error> {
    let created_by = get_commit_creator(&mut db, &commit_id).await?;
    let user = auth.authorize_delete_commit(&bearer, created_by).await?;
    delete_commit(&mut db, commit_id).await?;
    webhooks.send(&user, WebhookEvent::CommitDeleted { commit_id });
    Ok(())
}
