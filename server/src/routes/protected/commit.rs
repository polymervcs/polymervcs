use axum::{extract::Multipart, response::IntoResponse, routing::post, Json, Router};
use common::{db::{blob::Blob, commit::{Commit, CommitId}, onetomany::{branchcommits::{BranchCommits, BranchCommitsId}, branchparents::Parent}, op::{commit::CommitArgs, get_latest_commit, get_parent}}, pvcserror::PVCSError};

use crate::auth::backend::AuthSession;

pub fn commit_router() -> Router<> {
    Router::new().route("/commit", post(post_commit))
}

async fn post_commit(auth_session: AuthSession, mut multipart: Multipart) -> Result<impl IntoResponse, PVCSError> {
    let blob_path = &auth_session.backend.blob_path;
    let db = &auth_session.backend.db.0;
    let r = db.r_transaction()?;

    let commit_args = CommitArgs::from_multipart(&mut multipart).await?;

    // Check if there's a later commit
    if let Some(Parent::Commit(parent_commit_id)) = get_parent(&r, &commit_args.branch_id)? {
        if let Some(latest_commit) = get_latest_commit(&r, &commit_args.branch_id)? {
            if latest_commit.commit_id != parent_commit_id {
                return Err(PVCSError::CommitError("Branch has commits beyond given parent".to_owned()));
            }
        }
    }    
    
    let commit_id = CommitId::new(commit_args.creation_time);
    
    // TODO: Parallelize
    for new_blob in &commit_args.new_blobs {
        let new_blob_path = blob_path.join(new_blob.blob_id.path());
        Blob::write(&new_blob_path, new_blob)?;
    }

    let rw = db.rw_transaction()?;
    rw.insert(Commit {
        commit_id,
        creation_time: commit_args.creation_time,
        message: commit_args.message,
        root_file_id: commit_args.root_file_id,
        user_id: commit_args.user_id,
    })?;
    rw.insert(BranchCommits {
        branch_commits_id: BranchCommitsId::new(commit_args.creation_time),
        branch_id: commit_args.branch_id.clone(),
        commit_id,
    })?;
    for ancestry in commit_args.new_ancestries {
        rw.insert(ancestry)?;
    }
    for file in commit_args.new_files {
        // TODO: validate file is within repository's blob size
        rw.insert(file)?;
    }
    rw.commit()?;

    Ok(Json(commit_id).into_response())
}
