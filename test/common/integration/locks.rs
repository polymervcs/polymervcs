//! Reading locks and lock rules from a repository database: `LockRuleDetails::get_all` (the rules with their
//! destination branches' full names, in the order they were made), `LockDisplayData::get_all` (every lock with its
//! branches' full names, sorted for display), `find_file_locks` (which branch each of a workspace's files locks toward,
//! and the lock there if there is one) and `FileLock::is_locked_by`.

use std::collections::HashMap;

use common::{
    auth::validation::serverurl::ServerUrl,
    client::lock::{FileLock, find_file_locks},
    db::{
        branch::{Branch, BranchId},
        lock::{Lock, LockDisplayData, LockId, LockType},
        lockrule::{LockRuleDestination, LockRuleDetails},
        onetomany::branchparents::Parent,
        user::UserId,
        workspaceid::WorkspaceId,
    },
    paths::RepoPath,
    testing::{TestRepo, Tree, rp},
    workspace::workspace::Workspace,
};
use rstest::rstest;
use uuid::Uuid;

fn tree(contents: &str) -> Tree {
    Tree::new().file("a.txt", contents)
}

async fn full_name(repo: &mut TestRepo, branch_id: BranchId) -> Result<String, anyhow::Error> {
    branch_id.get_full_branch_name(&mut repo.db).await
}

async fn destination(repo: &mut TestRepo, branch_id: BranchId) -> Result<LockRuleDestination, anyhow::Error> {
    Ok(LockRuleDestination { branch_id, full_branch_name: full_name(repo, branch_id).await? })
}

async fn lock_row(repo: &mut TestRepo, lock_id: LockId) -> Result<Lock, anyhow::Error> {
    Lock::filter_by_lock_id(lock_id).first().exec(&mut repo.db).await?
        .ok_or_else(|| anyhow::anyhow!("Lock {lock_id:?} not in the database"))
}

/// `main`, `main/feature` made from `main`'s first commit, and `main/feature/fix` made from `main/feature` before it
/// had commits.
async fn branches(repo: &mut TestRepo) -> Result<(BranchId, BranchId), anyhow::Error> {
    let first = repo.commit(repo.main, &tree("1")).await?;
    let feature = repo.branch("feature", Parent::Commit(first)).await?;
    let fix = repo.branch("fix", Parent::Branch(feature)).await?;
    Ok((feature, fix))
}

mod lock_rule_details {
    use super::*;

    async fn get_all(repo: &mut TestRepo) -> Result<Vec<LockRuleDetails>, anyhow::Error> {
        LockRuleDetails::get_all(&mut repo.db).await
    }

    #[tokio::test]
    async fn no_rules() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        branches(&mut repo).await?;
        assert_eq!(get_all(&mut repo).await?, vec![]);
        Ok(())
    }

    #[tokio::test]
    async fn a_rule_as_saved() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let lock_rule_id = repo.lock_rule("!art/", &[main], &["main/experiments/*", "*/scratch"]).await?;

        assert_eq!(get_all(&mut repo).await?, vec![LockRuleDetails {
            lock_rule_id,
            destinations: vec![LockRuleDestination { branch_id: main, full_branch_name: "main".to_string() }],
            excluded_branches: vec!["main/experiments/*".to_string(), "*/scratch".to_string()],
            pattern: "!art/".to_string(),
        }]);
        Ok(())
    }

    /// Later rules win, so the order they were made in is the order that matters, not the order of their patterns.
    #[tokio::test]
    async fn rules_come_in_the_order_they_were_made() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let mut lock_rule_ids = vec![];
        for pattern in ["*.psd", "!*.png", "*.blend", "*.png", "a/"] {
            lock_rule_ids.push(repo.lock_rule(pattern, &[main], &[]).await?);
        }

        let rules = get_all(&mut repo).await?;
        assert_eq!(rules.iter().map(|rule| rule.lock_rule_id).collect::<Vec<_>>(), lock_rule_ids);
        assert_eq!(rules.iter().map(|rule| rule.pattern.as_str()).collect::<Vec<_>>(), ["*.psd", "!*.png", "*.blend", "*.png", "a/"]);
        Ok(())
    }

    /// Full names go through what each branch was made from: `main/feature` from a commit, `main/feature/fix` from a
    /// branch.
    #[tokio::test]
    async fn destinations_have_full_names_and_are_sorted_by_them() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let (feature, fix) = branches(&mut repo).await?;
        let art = repo.branch("art", Parent::Branch(main)).await?;
        repo.lock_rule("*.png", &[fix, art, main, feature], &[]).await?;

        let rules = get_all(&mut repo).await?;
        assert_eq!(rules.len(), 1);
        assert_eq!(rules[0].destinations, vec![
            LockRuleDestination { branch_id: main, full_branch_name: "main".to_string() },
            LockRuleDestination { branch_id: art, full_branch_name: "main/art".to_string() },
            LockRuleDestination { branch_id: feature, full_branch_name: "main/feature".to_string() },
            LockRuleDestination { branch_id: fix, full_branch_name: "main/feature/fix".to_string() },
        ]);
        Ok(())
    }

    #[tokio::test]
    async fn each_rule_has_its_own_destinations() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let (feature, fix) = branches(&mut repo).await?;
        repo.lock_rule("*.png", &[main], &[]).await?;
        repo.lock_rule("*.psd", &[feature, fix], &[]).await?;
        repo.lock_rule("*.blend", &[], &[]).await?;

        let names = get_all(&mut repo).await?.into_iter()
            .map(|rule| (rule.pattern, rule.destinations.into_iter().map(|destination| destination.full_branch_name).collect::<Vec<_>>()))
            .collect::<Vec<_>>();
        assert_eq!(names, vec![
            ("*.png".to_string(), vec!["main".to_string()]),
            ("*.psd".to_string(), vec!["main/feature".to_string(), "main/feature/fix".to_string()]),
            ("*.blend".to_string(), vec![]),
        ]);
        Ok(())
    }

    /// The server won't delete a branch a lock rule goes to, but a destination row left pointing at a branch that's
    /// gone (the fixture deletes it without checking) is dropped rather than failing every lock check.
    #[tokio::test]
    async fn a_destination_whose_branch_is_gone_is_left_out() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let gone = repo.branch("gone", Parent::Branch(main)).await?;
        repo.lock_rule("*.png", &[gone, main], &[]).await?;
        repo.delete_branch(gone).await?;

        let rules = get_all(&mut repo).await?;
        assert_eq!(rules.len(), 1);
        assert_eq!(rules[0].destinations, vec![LockRuleDestination { branch_id: main, full_branch_name: "main".to_string() }]);
        Ok(())
    }
}

mod lock_display_data {
    use super::*;

    async fn get_all(repo: &mut TestRepo) -> Result<Vec<LockDisplayData>, anyhow::Error> {
        LockDisplayData::get_all(&mut repo.db).await
    }

    #[tokio::test]
    async fn no_locks() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        repo.lock_rule("*.png", &[main], &[]).await?;
        assert_eq!(get_all(&mut repo).await?, vec![]);
        Ok(())
    }

    #[tokio::test]
    async fn a_lock_with_its_branch_names() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let (feature, fix) = branches(&mut repo).await?;
        let lock_id = repo.lock("a.png", feature, fix).await?;

        assert_eq!(get_all(&mut repo).await?, vec![LockDisplayData {
            lock: lock_row(&mut repo, lock_id).await?,
            destination_full_branch_name: "main/feature".to_string(),
            holder_full_branch_name: "main/feature/fix".to_string(),
        }]);
        Ok(())
    }

    #[tokio::test]
    async fn a_retained_lock_is_held_by_its_commits_branch() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let (_, fix) = branches(&mut repo).await?;
        let holder_commit = repo.commit(fix, &tree("fix")).await?;
        let lock_id = repo.retained_lock("a.png", main, holder_commit).await?;

        let locks = get_all(&mut repo).await?;
        assert_eq!(locks.len(), 1);
        assert_eq!(locks[0].lock, lock_row(&mut repo, lock_id).await?);
        assert_eq!(locks[0].lock.lock_type, LockType::Retained);
        assert_eq!(locks[0].lock.holder_commit_id, Some(holder_commit));
        assert_eq!((locks[0].destination_full_branch_name.as_str(), locks[0].holder_full_branch_name.as_str()), ("main", "main/feature/fix"));
        Ok(())
    }

    /// Sorted by path, then by destination, comparing bytes, so capitals come before lower case. A path has at most
    /// one lock toward each branch.
    #[tokio::test]
    async fn sorted_by_path_then_destination() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let (feature, fix) = branches(&mut repo).await?;
        repo.lock("b.png", main, main).await?;
        repo.lock("a.png", fix, fix).await?;
        repo.lock("art/z.png", main, feature).await?;
        repo.lock("a.png", main, fix).await?;
        repo.lock("Z.png", feature, fix).await?;
        repo.lock("a.png", feature, fix).await?;

        let locks = get_all(&mut repo).await?.into_iter()
            .map(|lock| (lock.lock.file_path, lock.destination_full_branch_name, lock.holder_full_branch_name))
            .collect::<Vec<_>>();
        let expected = [
            ("Z.png", "main/feature", "main/feature/fix"),
            ("a.png", "main", "main/feature/fix"),
            ("a.png", "main/feature", "main/feature/fix"),
            ("a.png", "main/feature/fix", "main/feature/fix"),
            ("art/z.png", "main", "main/feature"),
            ("b.png", "main", "main"),
        ];
        assert_eq!(locks, expected.map(|(path, destination, holder)| (rp(path), destination.to_string(), holder.to_string())));
        Ok(())
    }

    /// Names are read when asked for, so a renamed branch shows its new name, under its children too.
    #[tokio::test]
    async fn branch_names_are_current() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let (feature, fix) = branches(&mut repo).await?;
        repo.lock("a.png", feature, fix).await?;
        Branch::update_by_branch_id(feature).name("art").exec(&mut repo.db).await?;

        let locks = get_all(&mut repo).await?;
        assert_eq!((locks[0].destination_full_branch_name.as_str(), locks[0].holder_full_branch_name.as_str()), ("main/art", "main/art/fix"));
        Ok(())
    }
}

mod file_locks {
    use super::*;

    /// What `find_file_locks` gives a workspace working from `branch`'s latest commit, or `branch` itself with none.
    async fn find(repo: &mut TestRepo, branch: BranchId, paths: &[&str]) -> Result<HashMap<RepoPath, FileLock>, anyhow::Error> {
        let working_parent = repo.working_parent(branch).await?;
        find_file_locks(&mut repo.db, &working_parent, paths.iter().map(|path| rp(path))).await
    }

    /// The full name of the branch each path locks toward, and whether it has a lock there.
    async fn summary(repo: &mut TestRepo, branch: BranchId, paths: &[&str]) -> Result<Vec<(String, String, bool)>, anyhow::Error> {
        let mut summary = find(repo, branch, paths).await?.into_iter()
            .map(|(path, file_lock)| (path.to_slash(), file_lock.destination.full_branch_name, file_lock.lock.is_some()))
            .collect::<Vec<_>>();
        summary.sort();
        Ok(summary)
    }

    fn row(path: &str, destination: &str, locked: bool) -> (String, String, bool) {
        (path.to_string(), destination.to_string(), locked)
    }

    /// With no rules, nothing locks, whatever locks there are, and the workspace's branch isn't even looked up.
    #[tokio::test]
    async fn no_rules() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        repo.lock("a.png", main, main).await?;
        assert_eq!(find(&mut repo, main, &["a.png", "b.png"]).await?, HashMap::new());

        let deleted = repo.commit(main, &tree("1")).await?;
        repo.delete_commit(deleted).await?;
        let result = find_file_locks(&mut repo.db, &Parent::Commit(deleted), [rp("a.png")]).await?;
        assert_eq!(result, HashMap::new());
        Ok(())
    }

    #[tokio::test]
    async fn a_covered_file_without_a_lock() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        repo.lock_rule("*.png", &[main], &[]).await?;

        let expected = HashMap::from([(rp("art/a.png"), FileLock { destination: destination(&mut repo, main).await?, lock: None })]);
        assert_eq!(find(&mut repo, main, &["art/a.png"]).await?, expected);
        Ok(())
    }

    #[tokio::test]
    async fn a_covered_file_with_its_lock() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let (_, fix) = branches(&mut repo).await?;
        repo.lock_rule("*.png", &[main], &[]).await?;
        let lock_id = repo.lock("a.png", main, fix).await?;

        let expected = HashMap::from([(rp("a.png"), FileLock {
            destination: destination(&mut repo, main).await?,
            lock: Some(lock_row(&mut repo, lock_id).await?),
        })]);
        assert_eq!(find(&mut repo, main, &["a.png"]).await?, expected);
        assert_eq!(find(&mut repo, fix, &["a.png"]).await?, expected);
        Ok(())
    }

    #[tokio::test]
    async fn a_retained_lock_counts() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let (feature, _) = branches(&mut repo).await?;
        repo.lock_rule("*.png", &[main], &[]).await?;
        let holder_commit = repo.commit(feature, &tree("feature")).await?;
        let lock_id = repo.retained_lock("a.png", main, holder_commit).await?;

        let file_locks = find(&mut repo, main, &["a.png"]).await?;
        assert_eq!(file_locks[rp("a.png").names()].lock, Some(lock_row(&mut repo, lock_id).await?));
        Ok(())
    }

    /// Only the paths asked for, and of those only the ones a rule locks: never-lock rules and paths no rule matches
    /// are left out. A lock on a path not asked for isn't given.
    #[tokio::test]
    async fn only_paths_asked_for_that_a_rule_locks() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        repo.lock_rule("*.png", &[main], &[]).await?;
        repo.lock_rule("!scratch/", &[main], &[]).await?;
        repo.lock_rule("art/", &[main], &[]).await?;
        repo.lock("b.png", main, main).await?;
        repo.lock("art/sketch.txt", main, main).await?;
        repo.lock("other.png", main, main).await?;

        let paths = ["a.png", "b.png", "a.txt", "scratch/c.png", "art/sketch.txt", "art/new.txt", "art"];
        assert_eq!(summary(&mut repo, main, &paths).await?, vec![
            row("a.png", "main", false),
            row("art/new.txt", "main", false),
            row("art/sketch.txt", "main", true),
            row("b.png", "main", true),
        ]);
        assert_eq!(find(&mut repo, main, &[]).await?, HashMap::new());
        Ok(())
    }

    /// A rule only applies on its destination branches and the branches under them.
    #[tokio::test]
    async fn rules_not_covering_the_branch() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let (feature, fix) = branches(&mut repo).await?;
        let art = repo.branch("art", Parent::Branch(main)).await?;
        repo.lock_rule("*.png", &[feature], &[]).await?;
        repo.lock("a.png", feature, feature).await?;

        assert_eq!(summary(&mut repo, main, &["a.png"]).await?, Vec::<(String, String, bool)>::new());
        assert_eq!(summary(&mut repo, art, &["a.png"]).await?, Vec::<(String, String, bool)>::new());
        assert_eq!(summary(&mut repo, feature, &["a.png"]).await?, vec![row("a.png", "main/feature", true)]);
        assert_eq!(summary(&mut repo, fix, &["a.png"]).await?, vec![row("a.png", "main/feature", true)]);
        Ok(())
    }

    #[tokio::test]
    async fn a_rule_excluding_the_branch() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let (feature, fix) = branches(&mut repo).await?;
        repo.lock_rule("*.png", &[main], &["main/feature/*"]).await?;

        assert_eq!(summary(&mut repo, fix, &["a.png"]).await?, Vec::<(String, String, bool)>::new());
        assert_eq!(summary(&mut repo, feature, &["a.png"]).await?, vec![row("a.png", "main", false)]);
        Ok(())
    }

    /// Each file locks toward the nearest destination at or above the workspace's branch, so a lock toward another
    /// branch is someone else's business.
    #[tokio::test]
    async fn only_the_lock_toward_the_files_destination() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let (feature, fix) = branches(&mut repo).await?;
        repo.lock_rule("*.png", &[main, feature], &[]).await?;
        repo.lock("a.png", main, main).await?;
        repo.lock("b.png", feature, fix).await?;

        assert_eq!(summary(&mut repo, fix, &["a.png", "b.png"]).await?, vec![
            row("a.png", "main/feature", false),
            row("b.png", "main/feature", true),
        ]);
        assert_eq!(summary(&mut repo, main, &["a.png", "b.png"]).await?, vec![
            row("a.png", "main", true),
            row("b.png", "main", false),
        ]);
        Ok(())
    }

    /// Different rules can send a branch's files to different destinations.
    #[tokio::test]
    async fn each_file_by_its_own_rule() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        let (feature, fix) = branches(&mut repo).await?;
        repo.lock_rule("*.png", &[main], &[]).await?;
        repo.lock_rule("*.psd", &[feature], &[]).await?;
        repo.lock("a.psd", feature, fix).await?;

        assert_eq!(summary(&mut repo, fix, &["a.png", "a.psd"]).await?, vec![
            row("a.png", "main", false),
            row("a.psd", "main/feature", true),
        ]);
        Ok(())
    }

    /// From a branch with no commits of its own (working from the branch), its latest commit, or an older one.
    #[tokio::test]
    async fn the_branch_comes_from_the_working_parent() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let (feature, fix) = branches(&mut repo).await?;
        repo.lock_rule("*.png", &[feature, fix], &[]).await?;

        assert_eq!(repo.working_parent(fix).await?, Parent::Branch(fix));
        assert_eq!(summary(&mut repo, fix, &["a.png"]).await?, vec![row("a.png", "main/feature/fix", false)]);

        repo.commit(fix, &tree("fix")).await?;
        assert!(matches!(repo.working_parent(fix).await?, Parent::Commit(_)));
        assert_eq!(summary(&mut repo, fix, &["a.png"]).await?, vec![row("a.png", "main/feature/fix", false)]);

        let older = repo.commit(feature, &tree("feature 1")).await?;
        repo.commit(feature, &tree("feature 2")).await?;
        let file_locks = find_file_locks(&mut repo.db, &Parent::Commit(older), [rp("a.png")]).await?;
        assert_eq!(file_locks[rp("a.png").names()].destination.full_branch_name, "main/feature");
        Ok(())
    }

    #[tokio::test]
    async fn the_workspaces_branch_is_gone() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        repo.lock_rule("*.png", &[main], &[]).await?;
        let deleted = repo.commit(main, &tree("1")).await?;
        repo.delete_commit(deleted).await?;

        let err = find_file_locks(&mut repo.db, &Parent::Commit(deleted), [rp("a.png")]).await.unwrap_err();
        assert_eq!(err.to_string(), "The workspace's branch no longer exists");
        Ok(())
    }

    /// The lock used to be taken out of the list as the first copy was found, so the second copy found no lock and,
    /// keyed by the same path, replaced the first: a locked file asked for twice came back unlocked.
    #[tokio::test]
    async fn a_path_asked_for_twice() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let main = repo.main;
        repo.lock_rule("*.png", &[main], &[]).await?;
        repo.lock("a.png", main, main).await?;

        assert_eq!(summary(&mut repo, main, &["a.png", "b.png", "a.png"]).await?, vec![
            row("a.png", "main", true),
            row("b.png", "main", false),
        ]);
        Ok(())
    }
}

mod is_locked_by {
    use super::*;

    const ME: UserId = UserId(Uuid::from_u128(1));
    const SOMEONE_ELSE: UserId = UserId(Uuid::from_u128(2));
    const HERE: WorkspaceId = WorkspaceId(Uuid::from_u128(5));
    const ELSEWHERE: WorkspaceId = WorkspaceId(Uuid::from_u128(6));

    fn workspace() -> Result<Workspace, anyhow::Error> {
        Ok(Workspace {
            workspace_id: HERE,
            name: "laptop".to_string(),
            user_id: ME,
            server_url: ServerUrl::try_new("127.0.0.1:1")?,
            working_parent: Parent::default(),
            active_merge: toasty::Json(None),
            files_matched_at: jiff::Timestamp::UNIX_EPOCH,
            pending_files: Default::default(),
        })
    }

    fn file_lock(lock: Option<(LockType, UserId, WorkspaceId)>) -> FileLock {
        let branch_id = BranchId(Uuid::from_u128(3));
        FileLock {
            destination: LockRuleDestination { branch_id, full_branch_name: "main".to_string() },
            lock: lock.map(|(lock_type, user_id, workspace_id)| Lock {
                lock_id: LockId(Uuid::from_u128(4)),
                file_path: rp("a.png"),
                destination_branch_id: branch_id,
                holder_branch_id: branch_id,
                holder_commit_id: None,
                lock_type,
                user_id,
                workspace_id,
                creation_time: jiff::Timestamp::UNIX_EPOCH,
                revision: 1,
            }),
        }
    }

    /// Only a `Locked` lock of the workspace's user. A lock of theirs from another workspace counts, as the server
    /// lets them commit over it and release it from any workspace; a retained lock is held by a commit, not anyone's
    /// workspace, so the file still needs locking.
    #[rstest]
    #[case::no_lock(None, false)]
    #[case::locked_here(Some((LockType::Locked, ME, HERE)), true)]
    #[case::locked_by_me_in_another_workspace(Some((LockType::Locked, ME, ELSEWHERE)), true)]
    #[case::locked_by_someone_else(Some((LockType::Locked, SOMEONE_ELSE, HERE)), false)]
    #[case::retained_by_me(Some((LockType::Retained, ME, HERE)), false)]
    #[case::retained_by_someone_else(Some((LockType::Retained, SOMEONE_ELSE, ELSEWHERE)), false)]
    fn only_my_own_locked_lock(#[case] lock: Option<(LockType, UserId, WorkspaceId)>, #[case] expected: bool) -> Result<(), anyhow::Error> {
        assert_eq!(file_lock(lock).is_locked_by(&workspace()?), expected);
        Ok(())
    }
}
