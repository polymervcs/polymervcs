#[cfg(feature = "server")]
use std::path::{Path, PathBuf};

#[cfg(feature = "server")]
use common::auth::IAuth;
#[cfg(feature = "server")]
use common::db::blob::BlobId;
use common::{clientargs::CommitEntry, db::{commit::CommitId, commitchange::CommitChange}};
#[cfg(feature = "server")]
use dioxus::{fullstack::{extract::Extension, TypedHeader, headers::{Authorization, authorization::Bearer}}};
use dioxus::{fullstack::ChunkedByteStream, prelude::*};

#[cfg(feature = "server")]
use crate::{blobstorage::BlobStorage, db::op::commit::{create_commit, delete_commit, edit_commit_message, from_stream, get_commit_changes, get_commit_creator, get_commit_files, read_meta}, events::events::Events, serverstate::{ServerAuth, ServerBlobStorage}};

#[get("/api/v1/commit/{commit_id}/files",
    Extension(auth): Extension<ServerAuth>,
    Extension(mut db): Extension<toasty::Db>,
    TypedHeader(bearer): TypedHeader<Authorization<Bearer>>
)]
pub(crate) async fn get_files_of_commit(commit_id: CommitId) -> Result<Vec<CommitEntry>, anyhow::Error> {
    auth.authorize_list_commits(&bearer).await?;
    get_commit_files(&mut db, commit_id).await
}

#[get("/api/v1/commit/{commit_id}/changes",
    Extension(auth): Extension<ServerAuth>,
    Extension(mut db): Extension<toasty::Db>,
    TypedHeader(bearer): TypedHeader<Authorization<Bearer>>
)]
pub(crate) async fn get_changes_of_commit(commit_id: CommitId) -> Result<Vec<CommitChange>, anyhow::Error> {
    auth.authorize_list_commits(&bearer).await?;
    get_commit_changes(&mut db, commit_id).await
}

#[post("/api/v1/commit",
    Extension(auth): Extension<ServerAuth>,
    Extension(mut db): Extension<toasty::Db>,
    Extension(events): Extension<Events>,
    Extension(blob_storage): Extension<ServerBlobStorage>,
    Extension(server_dir): Extension<PathBuf>,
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
        match blob_storage.write_blob(&server_dir, new_blob).await {
            Ok(true) => written_blob_ids.push(new_blob.blob_id),
            Ok(false) => {},
            Err(err) => {
                error!("{err}");
                rollback_blobs(&blob_storage, &server_dir, &written_blob_ids).await;
                return Err(err);
            }
        }
    }

    match create_commit(&mut db, &events, user.id, commit_args).await {
        Ok(commit_id) => Ok(commit_id),
        Err(err) => {
            error!("{err}");
            rollback_blobs(&blob_storage, &server_dir, &written_blob_ids).await;
            Err(err)
        }
    }
}

#[cfg(feature = "server")]
async fn rollback_blobs(blob_storage: &BlobStorage, server_dir: &Path, blob_ids: &[BlobId]) {
    for blob_id in blob_ids {
        if let Err(err) = blob_storage.delete_blob(server_dir, blob_id).await {
            error!("Failed to roll back blob {blob_id:?} after a failed commit: {err}");
        }
    }
}

#[patch("/api/v1/commit/message",
    Extension(auth): Extension<ServerAuth>,
    Extension(mut db): Extension<toasty::Db>,
    Extension(events): Extension<Events>,
    TypedHeader(bearer): TypedHeader<Authorization<Bearer>>
)]
pub(crate) async fn patch_commit_message(commit_id: CommitId, message: String) -> Result<(), anyhow::Error> {
    let created_by = get_commit_creator(&mut db, &commit_id).await?;
    let user = auth.authorize_edit_commit_message(&bearer, created_by).await?;
    Ok(edit_commit_message(&mut db, &events, user.id, commit_id, message).await?)
}

#[delete("/api/v1/commit/{commit_id}",
    Extension(auth): Extension<ServerAuth>,
    Extension(mut db): Extension<toasty::Db>,
    Extension(events): Extension<Events>,
    TypedHeader(bearer): TypedHeader<Authorization<Bearer>>
)]
pub(crate) async fn delete_commit_route(commit_id: CommitId) -> Result<(), anyhow::Error> {
    let created_by = get_commit_creator(&mut db, &commit_id).await?;
    let user = auth.authorize_delete_commit(&bearer, created_by).await?;
    delete_commit(&mut db, &events, user.id, commit_id).await
}
