use axum::{extract::Multipart, response::IntoResponse, routing::post, Router};
use chrono::Utc;
use common::{db::{commit::{Commit, CommitId}, committedfile::CommittedFile, file::FileEntry, onetomany::branchcommits::{BranchCommits, BranchCommitsId}, op::{self, commit::CommitArgs}, repository::{Repository, RepositoryId}}, pvcserror::PVCSError};

use crate::auth::backend::AuthSession;

pub fn commit_router() -> Router<> {
    Router::new().route("/commit", post(post_commit))
}

async fn post_commit(auth_session: AuthSession, mut multipart: Multipart) -> Result<impl IntoResponse, PVCSError> {
    let db = &auth_session.backend.db.0;
    let r = db.r_transaction()?;
    let blob_size = r.get().primary::<Repository>(RepositoryId::default())?.unwrap().blob_size;

    let commit_args = CommitArgs::from_multipart(&mut multipart).await?;

    let root_file = CommittedFile {
        file_id: commit_args.root_file_id,
        entry: FileEntry::Directory,
    };
    
    let creation_time = Utc::now();
    let commit_id = CommitId::new(creation_time);

    let rw = db.rw_transaction()?;{
        rw.insert(Commit {
            commit_id,
            creation_time,
            message: commit_args.message.clone(),
            root_file_id: commit_args.root_file_id,
        })?;
        rw.insert(BranchCommits {
            branch_commits_id: BranchCommitsId::new(creation_time),
            branch_id: commit_args.branch_id.clone(),
            commit_id,
        })?;
        for ancestry in commit_args.new_ancestries {
            rw.insert(ancestry)?;
        }
    }   
    rw.commit()?;

    Ok(())
}
