//! What a server sends a client that asks to sync, for tests that serve a sync from a mock server: [`server_sync`]
//! reads the response from a [`TestRepo`](super::TestRepo)'s database, and [`sync_frame`] is the body that carries it.
//!
//! ```
//! use common::testing::{TestRepo, Tree, sync::{server_sync, sync_frame}};
//!
//! # async fn example() -> Result<(), anyhow::Error> {
//! let mut repo = TestRepo::new().await?;
//! repo.commit(repo.main, &Tree::new().file("a.txt", "a")).await?;
//! // What a client that never synced is sent
//! let body = sync_frame(server_sync(&mut repo.db, 0).await?);
//! # Ok(())
//! # }
//! ```

use dioxus::fullstack::{CborEncoding, encode_stream_frame};

use crate::{
    clientargs::SyncResponse,
    db::{
        branch::{Branch, DeletedBranch},
        commit::{Commit, DeletedCommit},
        commitchange::CommitChange,
        committedfile::CommittedFile,
        lock::{DeletedLock, Lock},
        lockrule::LockRule,
        manytomany::{ancestry::Ancestry, lockruledestinations::LockRuleDestinations},
        onetomany::{branchcommits::BranchCommits, branchparents::BranchParents},
        repository::{Repository, RepositoryId},
    },
};

/// What the server sends a client at `since_revision`, read as `sync` in the server's `db/op/sync.rs` reads it. `common`
/// can't call the server, so this mirrors it: keep the two alike.
pub async fn server_sync(db: &mut toasty::Db, since_revision: u64) -> Result<SyncResponse, anyhow::Error> {
    let repository = Repository::get_by_repository_id(&mut *db, RepositoryId::ONLY).await?;
    let full_resync = since_revision < repository.pruned_revision;
    let since = if full_resync { 0 } else { since_revision };

    Ok(SyncResponse {
        full_resync,
        branches: Branch::filter(Branch::fields().revision().gt(since)).exec(&mut *db).await?,
        commits: Commit::filter(Commit::fields().revision().gt(since)).exec(&mut *db).await?,
        branch_commits: BranchCommits::filter(BranchCommits::fields().revision().gt(since)).exec(&mut *db).await?,
        branch_parents: BranchParents::filter(BranchParents::fields().revision().gt(since)).exec(&mut *db).await?,
        committed_files: CommittedFile::filter(CommittedFile::fields().revision().gt(since)).exec(&mut *db).await?,
        ancestries: Ancestry::filter(Ancestry::fields().revision().gt(since)).exec(&mut *db).await?,
        commit_changes: CommitChange::filter(CommitChange::fields().revision().gt(since)).exec(&mut *db).await?,
        locks: Lock::filter(Lock::fields().revision().gt(since)).exec(&mut *db).await?,
        lock_rules: LockRule::all().exec(&mut *db).await?,
        lock_rule_destinations: LockRuleDestinations::all().exec(&mut *db).await?,
        deleted_branches: DeletedBranch::filter(DeletedBranch::fields().revision().gt(since)).exec(&mut *db).await?
            .into_iter().map(|deleted| deleted.branch_id).collect(),
        deleted_commits: DeletedCommit::filter(DeletedCommit::fields().revision().gt(since)).exec(&mut *db).await?
            .into_iter().map(|deleted| deleted.commit_id).collect(),
        deleted_locks: DeletedLock::filter(DeletedLock::fields().revision().gt(since)).exec(&mut *db).await?
            .into_iter().map(|deleted| deleted.lock_id).collect(),
        repository,
    })
}

/// The body the server sends for `response`: one CBOR frame.
#[must_use]
pub fn sync_frame(response: SyncResponse) -> Vec<u8> {
    encode_stream_frame::<SyncResponse, CborEncoding>(response).expect("a sync response encodes").to_vec()
}
