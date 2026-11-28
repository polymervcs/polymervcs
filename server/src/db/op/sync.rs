use common::{clientargs::SyncResponse, db::{branch::{Branch, BranchId, DeletedBranch}, commit::{Commit, CommitId, DeletedCommit}, commitchange::CommitChange, committedfile::CommittedFile, lock::{DeletedLock, Lock, LockId}, lockrule::LockRule, manytomany::{ancestry::Ancestry, lockruledestinations::LockRuleDestinations}, onetomany::{branchcommits::BranchCommits, branchparents::BranchParents}, filepath::FilePath, repository::{Repository, RepositoryId}}};

pub async fn sync(db: &mut dyn toasty::Executor, since_revision: u64) -> Result<SyncResponse, anyhow::Error> {
    // Everything is read from one snapshot, so the revision sent covers exactly the rows sent with it
    // and pruning can't remove tombstones after the check below has passed.
    let mut tx = db.transaction().await?;

    let Some(repository) = Repository::filter_by_repository_id(RepositoryId::default()).first().exec(&mut tx).await? else {
        return Err(anyhow::anyhow!("Could not read Repository table"));
    };

    let full_resync = since_revision < repository.pruned_revision;
    let since_revision = if full_resync { 0 } else { since_revision };

    let (branches, commits, branch_commits, branch_parents, committed_files, file_paths, ancestries, commit_changes) = toasty::batch((
        Branch::filter(Branch::fields().revision().gt(&since_revision)),
        Commit::filter(Commit::fields().revision().gt(&since_revision)),
        BranchCommits::filter(BranchCommits::fields().revision().gt(&since_revision)),
        BranchParents::filter(BranchParents::fields().revision().gt(&since_revision)),
        CommittedFile::filter(CommittedFile::fields().revision().gt(&since_revision)),
        FilePath::filter(FilePath::fields().revision().gt(&since_revision)),
        Ancestry::filter(Ancestry::fields().revision().gt(&since_revision)),
        CommitChange::filter(CommitChange::fields().revision().gt(&since_revision)),
    )).exec(&mut tx).await?;

    let locks = Lock::filter(Lock::fields().revision().gt(&since_revision)).exec(&mut tx).await?;
    let lock_rules = LockRule::all().exec(&mut tx).await?;
    let lock_rule_destinations = LockRuleDestinations::all().exec(&mut tx).await?;

    let deleted_branches: Vec<BranchId> = DeletedBranch::filter(DeletedBranch::fields().revision().gt(&since_revision))
        .exec(&mut tx).await?
        .into_iter().map(|deleted| deleted.branch_id).collect();

    let deleted_commits: Vec<CommitId> = DeletedCommit::filter(DeletedCommit::fields().revision().gt(&since_revision))
        .exec(&mut tx).await?
        .into_iter().map(|deleted| deleted.commit_id).collect();

    let deleted_locks: Vec<LockId> = DeletedLock::filter(DeletedLock::fields().revision().gt(&since_revision))
        .exec(&mut tx).await?
        .into_iter().map(|deleted| deleted.lock_id).collect();

    tx.commit().await?;

    Ok(SyncResponse { repository, full_resync, branches, commits, branch_commits, branch_parents, committed_files, file_paths, ancestries, commit_changes, locks, lock_rules, lock_rule_destinations, deleted_branches, deleted_commits, deleted_locks })
}
