use std::collections::HashSet;

use common::{client::syncdb::{EDITED_RETENTION}, clientargs::SyncResponse, db::{branch::{Branch, BranchId, DeletedBranch, EditedBranch}, commit::{Commit, CommitId, DeletedCommit, EditedCommit}, committedfile::CommittedFile, lock::Lock, manytomany::ancestry::Ancestry, onetomany::{branchcommits::BranchCommits, branchparents::BranchParents}, filepath::FilePath, repository::{Repository, RepositoryId}}};

pub async fn sync(db: &mut dyn toasty::Executor, since: jiff::Timestamp) -> Result<SyncResponse, anyhow::Error> {
    let Some(repository) = Repository::filter_by_repository_id(RepositoryId::default()).first().exec(db).await? else {
        return Err(anyhow::anyhow!("Could not read Repository table"));
    };

    let full_resync = since < jiff::Timestamp::now() - EDITED_RETENTION;
    let effective_since = if full_resync { jiff::Timestamp::UNIX_EPOCH } else { since };

    let (mut branches , mut commits, branch_commits, branch_parents, committed_files, file_paths, ancestries ) = toasty::batch((
        Branch::filter(Branch::fields().creation_time().gt(&effective_since)),
        Commit::filter(Commit::fields().creation_time().gt(&effective_since)),
        BranchCommits::filter(BranchCommits::fields().creation_time().gt(&effective_since)),
        BranchParents::filter(BranchParents::fields().creation_time().gt(&effective_since)),
        CommittedFile::filter(CommittedFile::fields().creation_time().gt(&effective_since)),
        FilePath::filter(FilePath::fields().creation_time().gt(&effective_since)),
        Ancestry::filter(Ancestry::fields().creation_time().gt(&effective_since)),
    )).exec(db).await?;

    // A rename/message edit leaves creation_time untouched, so a branch or commit edited
    // since `since` but created before it won't show up in the creation_time-filtered lists
    // above. When we're already sending everything (full_resync) this is redundant - those
    // rows are included regardless - so only do it for an incremental sync.
    if !full_resync {
        let already_sent: HashSet<BranchId> = branches.iter().map(|branch| branch.branch_id).collect();
        let edited_branch_ids: HashSet<BranchId> = EditedBranch::filter(EditedBranch::fields().time().gt(&since)).exec(db).await?
            .into_iter().map(|edited| edited.branch_id).collect();
        for branch_id in edited_branch_ids {
            if already_sent.contains(&branch_id) { continue; }
            if let Some(branch) = Branch::filter_by_branch_id(&branch_id).first().exec(db).await? {
                branches.push(branch);
            }
        }

        let already_sent: HashSet<CommitId> = commits.iter().map(|commit| commit.commit_id).collect();
        let edited_commit_ids: HashSet<CommitId> = EditedCommit::filter(EditedCommit::fields().time().gt(&since)).exec(db).await?
            .into_iter().map(|edited| edited.commit_id).collect();
        for commit_id in edited_commit_ids {
            if already_sent.contains(&commit_id) { continue; }
            if let Some(commit) = Commit::filter_by_commit_id(&commit_id).first().exec(db).await? {
                commits.push(commit);
            }
        }
    }

    // Locks have no delete/release path in the codebase yet, so there's no way
    // for a client to learn about a released lock via a delta; just send the
    // full (small) table every time instead of solving that speculatively.
    let locks = Lock::all().exec(db).await?;

    let deleted_branches: Vec<BranchId> = DeletedBranch::filter(DeletedBranch::fields().time().gt(&since))
        .exec(db).await?
        .into_iter().map(|deleted| deleted.branch_id).collect();

    let deleted_commits: Vec<CommitId> = DeletedCommit::filter(DeletedCommit::fields().time().gt(&since))
        .exec(db).await?
        .into_iter().map(|deleted| deleted.commit_id).collect();

    Ok(SyncResponse { repository, branches, commits, branch_commits, branch_parents, committed_files, file_paths, ancestries, locks, deleted_branches, deleted_commits })
}
