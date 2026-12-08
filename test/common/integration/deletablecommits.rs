//! Which commits the GUI offers to delete, worked out from already loaded data by
//! `FindCommitsAndDisplayData::deletable_commit_ids`, on hand-built histories. A commit can be deleted when it's the
//! latest on its branch, no branch was made from it, nothing merged from it and it holds no lock, so deleting it never
//! changes another commit's history.

use std::collections::{BTreeMap, BTreeSet, HashMap};

use common::{
    client::{BranchParentDisplayData, CommitDisplayData, FindCommitsAndDisplayData},
    db::{
        branch::{Branch, BranchId},
        commit::{Commit, CommitId},
        file::FileId,
        onetomany::branchparents::Parent,
        user::UserId,
    },
};
use proptest::prelude::*;
use rstest::rstest;
use uuid::Uuid;

/// A branch ID made from the name, so different names get different IDs
fn branch_id(name: &str) -> BranchId {
    // FNV-1a
    let id = name.bytes().fold(0x6c62272e07bb014262b821756295c58d_u128, |hash, byte| (hash ^ byte as u128).wrapping_mul(0x0000000001000000000000000000013B));
    BranchId(Uuid::from_u128(id))
}

fn branch(name: &str) -> Branch {
    Branch {
        branch_id: branch_id(name),
        name: name.to_string(),
        creation_time: jiff::Timestamp::UNIX_EPOCH,
        user_id: UserId::default(),
        revision: 0,
        branch_commits: Default::default(),
        branch_parent: Default::default(),
    }
}

/// A history built up the way the server records one. Commits and branches are named by the caller; `main` is there
/// from the start.
struct History(FindCommitsAndDisplayData);

impl History {
    fn new() -> Self {
        let mut data = FindCommitsAndDisplayData::default();
        data.branches.insert(branch_id("main"), branch("main"));
        data.branch_full_names.insert(branch_id("main"), "main".to_string());
        History(data)
    }

    fn branch_of(&self, commit: u64) -> Branch {
        self.0.commits.iter()
            .find(|cdd| cdd.commit.commit_id == CommitId(commit))
            .map(|cdd| cdd.branch.clone())
            .unwrap_or_else(|| panic!("commit {commit} isn't in the history"))
    }

    fn add_commit(mut self, id: u64, on: &str, parent: Option<u64>, merge_from: Option<u64>) -> Self {
        assert!(self.0.branches.contains_key(&branch_id(on)), "branch {on} isn't in the history");
        self.0.commits.push(CommitDisplayData {
            commit: Commit {
                commit_id: CommitId(id),
                root_file_id: FileId(Uuid::from_u128(id as u128)),
                message: format!("commit {id}"),
                creation_time: jiff::Timestamp::UNIX_EPOCH,
                user_id: UserId::default(),
                parent_commit_id: parent.map(CommitId),
                merge_from_commit_id: merge_from.map(CommitId),
                revision: id,
                branch_commit: Default::default(),
            },
            branch: branch(on),
        });
        self
    }

    /// Commit `id` on branch `on`, after `parent`
    fn commit(self, id: u64, on: &str, parent: Option<u64>) -> Self {
        self.add_commit(id, on, parent, None)
    }

    /// Commit `id` on branch `on`, after `parent`, merging from commit `from`
    fn merge(self, id: u64, on: &str, parent: Option<u64>, from: u64) -> Self {
        self.add_commit(id, on, parent, Some(from))
    }

    fn add_branch(mut self, name: &str, parent: Parent, parent_branch: Branch) -> Self {
        let parent_name = self.0.branch_full_names[&parent_branch.branch_id].clone();
        self.0.branches.insert(branch_id(name), branch(name));
        self.0.branch_full_names.insert(branch_id(name), format!("{parent_name}/{name}"));
        self.0.branch_parents.insert(branch_id(name), BranchParentDisplayData { branch: branch(name), parent_branch, parent });
        self
    }

    /// Branch `name`, made from commit `commit`
    fn branch_from_commit(self, name: &str, commit: u64) -> Self {
        let parent_branch = self.branch_of(commit);
        self.add_branch(name, Parent::Commit(CommitId(commit)), parent_branch)
    }

    /// Branch `name`, made from branch `parent` (which starts it where `parent` starts, not at its latest commit)
    fn branch_from_branch(self, name: &str, parent: &str) -> Self {
        let parent_branch = self.0.branches[&branch_id(parent)].clone();
        self.add_branch(name, Parent::Branch(branch_id(parent)), parent_branch)
    }

    /// A lock held by commit `commit`
    fn lock(mut self, commit: u64) -> Self {
        self.0.lock_holder_commit_ids.insert(CommitId(commit));
        self
    }

    fn reversed(mut self) -> Self {
        self.0.commits.reverse();
        self
    }

    fn deletable(&self) -> Vec<u64> {
        let mut deletable = self.0.deletable_commit_ids().into_iter().map(|commit_id| commit_id.0).collect::<Vec<_>>();
        deletable.sort();
        deletable
    }
}

/// `main`: 1 ← 2
fn two_on_main() -> History {
    History::new().commit(1, "main", None).commit(2, "main", Some(1))
}

#[test]
fn nothing_to_delete_without_commits() {
    assert_eq!(History::new().deletable(), [0; 0]);
    assert_eq!(History(FindCommitsAndDisplayData::default()).deletable(), [0; 0]);
    assert_eq!(History::new().branch_from_branch("dev", "main").deletable(), [0; 0]);
}

#[test]
fn a_lone_commit_can_be_deleted() {
    assert_eq!(History::new().commit(1, "main", None).deletable(), [1]);
}

#[test]
fn only_the_latest_commit_on_a_branch() {
    let history = History::new().commit(1, "main", None).commit(2, "main", Some(1)).commit(3, "main", Some(2));
    assert_eq!(history.deletable(), [3]);
}

#[test]
fn the_order_commits_are_listed_in_does_not_matter() {
    let history = History::new().commit(1, "main", None).commit(2, "main", Some(1)).commit(3, "main", Some(2));
    assert_eq!(history.reversed().deletable(), [3]);

    let history = History::new()
        .commit(10, "main", None).commit(5, "main", Some(10)).commit(7, "main", Some(5))
        .branch_from_commit("dev", 10).commit(1, "dev", Some(10)).commit(20, "dev", Some(1));
    assert_eq!(history.deletable(), [7, 20]);
    assert_eq!(history.reversed().deletable(), [7, 20]);
}

#[test]
fn the_latest_commit_on_each_branch() {
    // main: 1 ← 2, dev from 1: 3 ← 4, fix from 3: 5
    let history = two_on_main()
        .branch_from_commit("dev", 1).commit(3, "dev", Some(1)).commit(4, "dev", Some(3))
        .branch_from_commit("fix", 3).commit(5, "fix", Some(3));
    assert_eq!(history.deletable(), [2, 4, 5]);
}

#[test]
fn not_a_commit_a_branch_was_made_from() {
    // Nothing on dev yet
    let history = two_on_main().branch_from_commit("dev", 2);
    assert_eq!(history.deletable(), [0; 0]);

    // dev's first commit comes after 2, but on another branch, so it's dev being made from 2 that keeps 2
    let history = two_on_main().branch_from_commit("dev", 2).commit(3, "dev", Some(2));
    assert_eq!(history.deletable(), [3]);

    // Made from a commit that isn't the latest: that one stays, the latest can go
    let history = two_on_main().branch_from_commit("dev", 1);
    assert_eq!(history.deletable(), [2]);

    // Several branches made from one commit
    let history = two_on_main().branch_from_commit("dev", 2).branch_from_commit("fix", 2).commit(3, "fix", Some(2));
    assert_eq!(history.deletable(), [3]);
}

#[test]
fn a_branch_made_from_a_branch_keeps_none_of_its_commits() {
    // A branch made from a branch starts where that branch starts, so it builds on none of its commits
    let history = two_on_main().branch_from_branch("dev", "main");
    assert_eq!(history.deletable(), [2]);

    let history = two_on_main().branch_from_branch("dev", "main").commit(3, "dev", None);
    assert_eq!(history.deletable(), [2, 3]);

    // dev from 1, with 3; fix from dev starts at 1 too, so it keeps 1 (already kept by dev) but not 3
    let history = two_on_main()
        .branch_from_commit("dev", 1).commit(3, "dev", Some(1))
        .branch_from_branch("fix", "dev").commit(4, "fix", Some(1));
    assert_eq!(history.deletable(), [2, 3, 4]);
}

#[test]
fn not_a_commit_merged_from() {
    // main: 1 ← 2 ← 4 (merging 3), dev from 1: 3
    let history = two_on_main()
        .branch_from_commit("dev", 1).commit(3, "dev", Some(1))
        .merge(4, "main", Some(2), 3);
    assert_eq!(history.deletable(), [4]);

    // Merged from a commit that's no longer the latest on its branch
    let history = two_on_main()
        .branch_from_commit("dev", 1).commit(3, "dev", Some(1)).commit(5, "dev", Some(3))
        .merge(4, "main", Some(2), 3);
    assert_eq!(history.deletable(), [4, 5]);

    // main's latest merged into dev
    let history = two_on_main()
        .branch_from_commit("dev", 1).commit(3, "dev", Some(1))
        .merge(4, "dev", Some(3), 2);
    assert_eq!(history.deletable(), [4]);

    // The merge commit itself can go once it's the latest
    let history = two_on_main()
        .branch_from_commit("dev", 1).commit(3, "dev", Some(1)).commit(5, "dev", Some(3))
        .merge(4, "main", Some(2), 3).commit(6, "main", Some(4));
    assert_eq!(history.deletable(), [5, 6]);
}

#[test]
fn not_a_commit_holding_a_lock() {
    assert_eq!(two_on_main().lock(2).deletable(), [0; 0]);
    assert_eq!(two_on_main().lock(1).deletable(), [2]);

    let history = two_on_main().branch_from_commit("dev", 1).commit(3, "dev", Some(1)).lock(3);
    assert_eq!(history.deletable(), [2]);
}

#[test]
fn only_commits_in_the_history() {
    // A lock, merge or branch naming a commit that isn't loaded adds nothing
    let history = two_on_main().lock(9);
    assert_eq!(history.deletable(), [2]);

    let mut history = two_on_main().merge(3, "main", Some(2), 9);
    history.0.branch_parents.insert(branch_id("dev"), BranchParentDisplayData { branch: branch("dev"), parent_branch: branch("main"), parent: Parent::Commit(CommitId(8)) });
    assert_eq!(history.deletable(), [3]);
}

#[derive(Debug, Clone, Copy)]
enum Blocker {
    NewerCommit,
    BranchMade,
    MergedFrom,
    Lock,
}

/// Each reason alone keeps main's latest commit, 2
#[rstest]
#[case::newer_commit(Blocker::NewerCommit, &[3])]
#[case::branch_made(Blocker::BranchMade, &[])]
#[case::merged_from(Blocker::MergedFrom, &[])]
#[case::lock(Blocker::Lock, &[])]
fn each_reason_alone_keeps_a_commit(#[case] blocker: Blocker, #[case] expected: &[u64]) {
    // dev from 1, with 4, so the merge has somewhere to be
    let history = two_on_main().branch_from_commit("dev", 1).commit(4, "dev", Some(1));
    let history = match blocker {
        Blocker::NewerCommit => history.commit(3, "main", Some(2)),
        Blocker::BranchMade => history.branch_from_commit("fix", 2),
        Blocker::MergedFrom => history.merge(5, "dev", Some(4), 2),
        Blocker::Lock => history.lock(2),
    };
    let mut expected = expected.to_vec();
    // dev's latest, unless the merge followed it
    expected.push(if let Blocker::MergedFrom = blocker { 5 } else { 4 });
    expected.sort();
    assert_eq!(history.deletable(), expected);
}

#[test]
fn every_reason_at_once() {
    let history = two_on_main()
        .branch_from_commit("dev", 2).commit(3, "dev", Some(2))
        .merge(4, "dev", Some(3), 2)
        .lock(2);
    assert_eq!(history.deletable(), [4]);
}

/// One step of building a random history. Indexes wrap around what exists at that point.
#[derive(Debug, Clone)]
enum Step {
    /// A commit on a branch
    Commit { branch: usize },
    /// A commit on a branch merging from another commit
    Merge { branch: usize, from: usize },
    /// A branch made from a commit
    BranchFromCommit { commit: usize },
    /// A branch made from a branch
    BranchFromBranch { branch: usize },
    /// A lock held by a commit
    Lock { commit: usize },
}

fn any_step() -> impl Strategy<Value = Step> {
    prop_oneof![
        4 => any::<usize>().prop_map(|branch| Step::Commit { branch }),
        1 => (any::<usize>(), any::<usize>()).prop_map(|(branch, from)| Step::Merge { branch, from }),
        2 => any::<usize>().prop_map(|commit| Step::BranchFromCommit { commit }),
        1 => any::<usize>().prop_map(|branch| Step::BranchFromBranch { branch }),
        1 => any::<usize>().prop_map(|commit| Step::Lock { commit }),
    ]
}

/// A history built from the steps, and the commits that should be deletable, worked out from how it was built rather
/// than from the data the function reads
fn build(steps: &[Step]) -> (History, BTreeSet<u64>) {
    let mut history = History::new();
    let mut branches = vec!["main".to_string()];
    // Where each branch starts: the commit its first commit comes after
    let mut starts = HashMap::from([("main".to_string(), None::<u64>)]);
    let mut latest = BTreeMap::<String, u64>::new();
    let mut commits = Vec::<u64>::new();
    let mut kept = BTreeSet::<u64>::new();

    for step in steps {
        match *step {
            Step::Commit { branch } | Step::Merge { branch, .. } => {
                let on = branches[branch % branches.len()].clone();
                let id = commits.len() as u64 + 1;
                let parent = latest.get(&on).copied().or(starts[&on]);
                let merge_from = match *step {
                    Step::Merge { from, .. } if !commits.is_empty() => Some(commits[from % commits.len()]),
                    _ => None,
                };
                history = history.add_commit(id, &on, parent, merge_from);
                kept.extend(merge_from);
                latest.insert(on, id);
                commits.push(id);
            },
            Step::BranchFromCommit { commit } => {
                if commits.is_empty() { continue; }
                let commit = commits[commit % commits.len()];
                let name = format!("b{}", branches.len());
                history = history.branch_from_commit(&name, commit);
                starts.insert(name.clone(), Some(commit));
                kept.insert(commit);
                branches.push(name);
            },
            Step::BranchFromBranch { branch } => {
                let parent = branches[branch % branches.len()].clone();
                let name = format!("b{}", branches.len());
                history = history.branch_from_branch(&name, &parent);
                starts.insert(name.clone(), starts[&parent]);
                branches.push(name);
            },
            Step::Lock { commit } => {
                if commits.is_empty() { continue; }
                let commit = commits[commit % commits.len()];
                history = history.lock(commit);
                kept.insert(commit);
            },
        }
    }

    let deletable = latest.into_values().filter(|commit| !kept.contains(commit)).collect();
    (history, deletable)
}

proptest! {
    #[test]
    fn deletable_on_random_histories(steps in prop::collection::vec(any_step(), 0..40), rotate in any::<usize>(), reverse in any::<bool>()) {
        let (mut history, expected) = build(&steps);
        // The order commits are loaded in doesn't matter
        if reverse { history.0.commits.reverse(); }
        let len = history.0.commits.len().max(1);
        history.0.commits.rotate_left(rotate % len);

        let deletable = history.deletable();
        prop_assert_eq!(deletable.iter().copied().collect::<BTreeSet<_>>(), expected);

        // At most one per branch
        let mut per_branch = HashMap::<BranchId, usize>::new();
        for cdd in history.0.commits.iter().filter(|cdd| deletable.contains(&cdd.commit.commit_id.0)) {
            *per_branch.entry(cdd.branch.branch_id).or_default() += 1;
        }
        prop_assert!(per_branch.values().all(|&count| count == 1), "at most one deletable commit per branch: {per_branch:?}");
    }
}
