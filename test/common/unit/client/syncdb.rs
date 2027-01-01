//! Applying a sync to the client's copy of the repository database: `apply_sync_response`, which writes what the
//! server sent, and `find_deleted_rows`, which works out what a full resync deleted.
//!
//! The server sends every row written since the client's revision, the IDs of the branches, commits and locks deleted
//! since then, and every lock rule. Applying that should leave the client with the server's rows, whatever it had. A
//! full resync, for a client behind what the server has pruned of its deletions, sends every row and no deletions, so
//! the client deletes the branches, commits and locks it has and wasn't sent.
//!
//! The tests build the server's database with `TestRepo` and read a response from it with `server_sync` (from
//! `common::testing::sync`), which mirrors the server's own `sync`. The client's database starts empty, as
//! `open_or_create_db` makes it before the first sync.
//!
//! Downloading the blobs a sync names (`download_blobs`) is tested in `download`, against a mock server.
//! `sync_db` as a whole, which puts these together, is tested in `sync_db`, against a mock server too, and
//! `open_and_update_db`, which runs it when the server's revision is newer than the client's, in `open_and_update_db`.

use std::{collections::BTreeMap, path::PathBuf};

use proptest::prelude::*;
use toasty_driver_turso::Turso;

use super::*;
use crate::{
    db::{
        branch::{BranchId, DeletedBranch},
        commit::{CommitId, DeletedCommit},
        commitchange::CommitChangeType,
        lock::{DeletedLock, LockId, LockType},
        lockrule::LockRuleId,
        onetomany::branchparents::Parent,
    },
    db_models,
    migrations::{DB_MIGRATIONS, migrate},
    testing::{TestRepo, Tree, rp, sync::server_sync},
};

/// An empty client database, as `open_or_create_db` makes one.
async fn client_db() -> Result<Db, anyhow::Error> {
    let db = Db::builder().models(db_models()).build(Turso::in_memory()).await?;
    migrate(&db, &DB_MIGRATIONS).await?;
    Ok(db)
}

/// The revision a client asks for what changed since, as `sync_db` reads it.
async fn client_revision(client: &mut Db) -> Result<u64, anyhow::Error> {
    Ok(match Repository::filter_by_repository_id(RepositoryId::ONLY).first().exec(client).await? {
        Some(repository) => repository.revision,
        None => 0,
    })
}

/// Syncs `client` from `repo` as `sync_db` does, without the blobs or a workspace: asks for what changed since its
/// revision, lists the deleted rows itself on a full resync, and applies the response. Returns what it applied.
async fn sync(client: &mut Db, repo: &mut TestRepo) -> Result<SyncResponse, anyhow::Error> {
    let since_revision = client_revision(client).await?;
    let mut response = server_sync(&mut repo.db, since_revision).await?;
    if response.full_resync {
        find_deleted_rows(client, &mut response).await?;
    }
    apply_sync_response(client, response.clone()).await?;
    Ok(response)
}

/// Every row of each table a sync writes, as JSON, sorted. The server's deletion records aren't synced, so they aren't
/// here.
async fn rows(db: &mut Db) -> Result<BTreeMap<&'static str, Vec<String>>, anyhow::Error> {
    fn json<T: Serialize>(rows: Vec<T>) -> Result<Vec<String>, anyhow::Error> {
        let mut rows = rows.iter().map(serde_json::to_string).collect::<Result<Vec<_>, _>>()?;
        rows.sort();
        Ok(rows)
    }

    Ok(BTreeMap::from([
        ("Repository", json(Repository::all().exec(&mut *db).await?)?),
        ("Branch", json(Branch::all().exec(&mut *db).await?)?),
        ("Commit", json(Commit::all().exec(&mut *db).await?)?),
        ("BranchCommits", json(BranchCommits::all().exec(&mut *db).await?)?),
        ("BranchParents", json(BranchParents::all().exec(&mut *db).await?)?),
        ("CommittedFile", json(CommittedFile::all().exec(&mut *db).await?)?),
        ("Ancestry", json(Ancestry::all().exec(&mut *db).await?)?),
        ("CommitChange", json(CommitChange::all().exec(&mut *db).await?)?),
        ("Lock", json(Lock::all().exec(&mut *db).await?)?),
        ("LockRule", json(LockRule::all().exec(&mut *db).await?)?),
        ("LockRuleDestinations", json(LockRuleDestinations::all().exec(&mut *db).await?)?),
    ]))
}

/// Fails, naming the table, unless the client has exactly the server's rows.
async fn check_in_sync(client: &mut Db, repo: &mut TestRepo) -> Result<(), anyhow::Error> {
    let client_rows = rows(client).await?;
    let server_rows = rows(&mut repo.db).await?;
    for (table, server_rows) in server_rows {
        let client_rows = &client_rows[table];
        anyhow::ensure!(
            *client_rows == server_rows,
            "{table} differs between the client and the server\nclient: {client_rows:#?}\nserver: {server_rows:#?}",
        );
    }
    Ok(())
}

// The server's writes that `TestRepo` has no helper for, as the server's `db/op` functions make them: each bumps the
// repository's revision and stamps what it writes with it.

async fn bump_revision(repo: &mut TestRepo) -> Result<u64, anyhow::Error> {
    let revision = Repository::get_by_repository_id(&mut repo.db, RepositoryId::ONLY).await?.revision + 1;
    Repository::update_by_repository_id(RepositoryId::ONLY).revision(revision).exec(&mut repo.db).await?;
    Ok(revision)
}

async fn rename_branch(repo: &mut TestRepo, branch_id: BranchId, name: &str) -> Result<(), anyhow::Error> {
    let revision = bump_revision(repo).await?;
    Branch::update_by_branch_id(branch_id).name(name).revision(revision).exec(&mut repo.db).await?;
    Ok(())
}

async fn edit_message(repo: &mut TestRepo, commit_id: CommitId, message: &str) -> Result<(), anyhow::Error> {
    let revision = bump_revision(repo).await?;
    Commit::update_by_commit_id(commit_id).message(message).revision(revision).exec(&mut repo.db).await?;
    Ok(())
}

/// As committing a locked file on the lock's holder branch retains the lock with that commit.
async fn retain_lock(repo: &mut TestRepo, lock_id: LockId, holder_commit_id: CommitId) -> Result<(), anyhow::Error> {
    let revision = bump_revision(repo).await?;
    Lock::update_by_lock_id(lock_id)
        .lock_type(LockType::Retained)
        .holder_commit_id(Some(holder_commit_id))
        .revision(revision)
        .exec(&mut repo.db).await?;
    Ok(())
}

async fn unlock(repo: &mut TestRepo, lock_id: LockId) -> Result<(), anyhow::Error> {
    let revision = bump_revision(repo).await?;
    Lock::filter_by_lock_id(lock_id).delete().exec(&mut repo.db).await?;
    toasty::create!(DeletedLock { lock_id, time: jiff::Timestamp::now(), revision }).exec(&mut repo.db).await?;
    Ok(())
}

/// As the server's `update_lock_rule` changes a rule's branches.
async fn set_destinations(repo: &mut TestRepo, lock_rule_id: &LockRuleId, destinations: &[BranchId]) -> Result<(), anyhow::Error> {
    bump_revision(repo).await?;
    LockRuleDestinations::filter_by_lock_rule_id(lock_rule_id).delete().exec(&mut repo.db).await?;
    for branch_id in destinations {
        toasty::create!(LockRuleDestinations { lock_rule_id: *lock_rule_id, branch_id: *branch_id }).exec(&mut repo.db).await?;
    }
    Ok(())
}

async fn delete_lock_rule(repo: &mut TestRepo, lock_rule_id: &LockRuleId) -> Result<(), anyhow::Error> {
    bump_revision(repo).await?;
    LockRuleDestinations::filter_by_lock_rule_id(lock_rule_id).delete().exec(&mut repo.db).await?;
    LockRule::filter_by_lock_rule_id(lock_rule_id).delete().exec(&mut repo.db).await?;
    Ok(())
}

/// `CommitChange` rows for a commit, written with the commit as the server writes them (`TestRepo` doesn't).
async fn record_changes(repo: &mut TestRepo, commit_id: CommitId, paths: &[&str]) -> Result<(), anyhow::Error> {
    let revision = Commit::get_by_commit_id(&mut repo.db, commit_id).await?.revision;
    for path in paths {
        toasty::create!(CommitChange {
            commit_id,
            path: rp(path),
            change_type: CommitChangeType::Added,
            is_dir: false,
            revision,
        }).exec(&mut repo.db).await?;
    }
    Ok(())
}

/// As the server's `clear_expired_deletions` does once every deletion is old enough: forgets them all, and sets the
/// pruned revision to the latest, so a client that synced before it gets a full resync.
async fn prune(repo: &mut TestRepo) -> Result<(), anyhow::Error> {
    bump_revision(repo).await?;
    let revisions = DeletedBranch::all().exec(&mut repo.db).await?.into_iter().map(|deleted| deleted.revision)
        .chain(DeletedCommit::all().exec(&mut repo.db).await?.into_iter().map(|deleted| deleted.revision))
        .chain(DeletedLock::all().exec(&mut repo.db).await?.into_iter().map(|deleted| deleted.revision))
        .collect::<Vec<_>>();
    let Some(pruned_revision) = revisions.into_iter().max() else { return Ok(()) };

    let repository = Repository::get_by_repository_id(&mut repo.db, RepositoryId::ONLY).await?;
    Repository::update_by_repository_id(RepositoryId::ONLY)
        .pruned_revision(pruned_revision.max(repository.pruned_revision))
        .exec(&mut repo.db).await?;
    DeletedBranch::all().delete().exec(&mut repo.db).await?;
    DeletedCommit::all().delete().exec(&mut repo.db).await?;
    DeletedLock::all().delete().exec(&mut repo.db).await?;
    Ok(())
}

/// A repository with something in every synced table: two commits on `main` (the second with `CommitChange`s), a
/// `feature` branch made from `main`'s first commit with a commit of its own, an `empty` branch made from `main` with
/// none, a lock and a retained lock, and two lock rules.
struct Server {
    repo: TestRepo,
    feature: BranchId,
    empty: BranchId,
    c1: CommitId,
    c2: CommitId,
    c3: CommitId,
    lock: LockId,
    rule1: LockRuleId,
    rule2: LockRuleId,
}

async fn server() -> Result<Server, anyhow::Error> {
    let mut repo = TestRepo::new().await?;
    let main = repo.main;
    let c1 = repo.commit(main, &Tree::new().file("a.txt", "a").file("b/c.txt", "c")).await?;
    let c2 = repo.commit(main, &Tree::new().file("a.txt", "a2").file("b/c.txt", "c").file("b/d.txt", "d")).await?;
    record_changes(&mut repo, c2, &["a.txt", "b/d.txt"]).await?;
    let feature = repo.branch("feature", Parent::Commit(c1)).await?;
    let c3 = repo.commit(feature, &Tree::new().file("a.txt", "a").dir("e")).await?;
    let empty = repo.branch("empty", Parent::Branch(main)).await?;
    let lock = repo.lock("a.txt", main, feature).await?;
    repo.retained_lock("b/c.txt", main, c3).await?;
    let rule1 = repo.lock_rule("*.png", &[main, feature], &[]).await?;
    let rule2 = repo.lock_rule("*.psd", &[main], &["main/empty"]).await?;
    Ok(Server { repo, feature, empty, c1, c2, c3, lock, rule1, rule2 })
}

#[tokio::test]
async fn the_first_sync_copies_every_row() -> Result<(), anyhow::Error> {
    let Server { mut repo, .. } = server().await?;
    let mut client = client_db().await?;
    assert_eq!(client_revision(&mut client).await?, 0);

    let response = sync(&mut client, &mut repo).await?;
    assert!(!response.full_resync);
    check_in_sync(&mut client, &mut repo).await?;
    // Every table had something to copy
    for (table, rows) in rows(&mut client).await? {
        assert!(!rows.is_empty(), "{table} is empty");
    }
    Ok(())
}

#[tokio::test]
async fn each_later_sync_brings_the_client_up_to_date() -> Result<(), anyhow::Error> {
    let mut repo = TestRepo::new().await?;
    let main = repo.main;
    let mut client = client_db().await?;
    sync(&mut client, &mut repo).await?;
    check_in_sync(&mut client, &mut repo).await?;

    let c1 = repo.commit(main, &Tree::new().file("a.txt", "a")).await?;
    sync(&mut client, &mut repo).await?;
    check_in_sync(&mut client, &mut repo).await?;

    let c2 = repo.commit(main, &Tree::new().file("a.txt", "a").file("b/c.txt", "c")).await?;
    record_changes(&mut repo, c2, &["b/c.txt"]).await?;
    let response = sync(&mut client, &mut repo).await?;
    // Only what's new, which the client adds to what it has
    assert!(!response.full_resync);
    assert_eq!(response.commits.iter().map(|commit| commit.commit_id).collect::<Vec<_>>(), [c2]);
    assert!(response.branches.is_empty());
    check_in_sync(&mut client, &mut repo).await?;

    let feature = repo.branch("feature", Parent::Commit(c1)).await?;
    repo.branch("from_feature", Parent::Branch(feature)).await?;
    sync(&mut client, &mut repo).await?;
    check_in_sync(&mut client, &mut repo).await?;

    repo.lock("a.txt", main, feature).await?;
    repo.lock_rule("*.png", &[main], &[]).await?;
    sync(&mut client, &mut repo).await?;
    check_in_sync(&mut client, &mut repo).await?;
    Ok(())
}

#[tokio::test]
async fn a_sync_with_nothing_new_changes_nothing() -> Result<(), anyhow::Error> {
    let Server { mut repo, .. } = server().await?;
    let mut client = client_db().await?;
    sync(&mut client, &mut repo).await?;
    let before = rows(&mut client).await?;

    let response = sync(&mut client, &mut repo).await?;
    assert!(response.commits.is_empty() && response.committed_files.is_empty() && response.locks.is_empty());
    // Lock rules are always sent whole
    assert_eq!(response.lock_rules.len(), 2);
    assert_eq!(rows(&mut client).await?, before);
    Ok(())
}

#[tokio::test]
async fn upserts_overwrite_rows() -> Result<(), anyhow::Error> {
    let Server { mut repo, feature, c1, c3, lock, .. } = server().await?;
    let mut client = client_db().await?;
    sync(&mut client, &mut repo).await?;

    rename_branch(&mut repo, feature, "renamed").await?;
    edit_message(&mut repo, c1, "A better message").await?;
    retain_lock(&mut repo, lock, c3).await?;
    let response = sync(&mut client, &mut repo).await?;
    assert_eq!(response.branches.len(), 1);
    check_in_sync(&mut client, &mut repo).await?;

    let branch = Branch::get_by_branch_id(&mut client, feature).await?;
    assert_eq!(branch.name, "renamed");
    assert_eq!(Branch::all().exec(&mut client).await?.len(), 3);
    let commit = Commit::get_by_commit_id(&mut client, c1).await?;
    assert_eq!(commit.message, "A better message");
    let lock = Lock::get_by_lock_id(&mut client, lock).await?;
    assert_eq!((lock.lock_type, lock.holder_commit_id), (LockType::Retained, Some(c3)));
    Ok(())
}

#[tokio::test]
async fn a_deleted_branch_takes_its_parent() -> Result<(), anyhow::Error> {
    let Server { mut repo, empty, .. } = server().await?;
    let mut client = client_db().await?;
    sync(&mut client, &mut repo).await?;
    assert!(BranchParents::filter_by_branch_id(empty).first().exec(&mut client).await?.is_some());

    repo.delete_branch(empty).await?;
    let response = sync(&mut client, &mut repo).await?;
    assert_eq!(response.deleted_branches, [empty]);
    check_in_sync(&mut client, &mut repo).await?;
    assert!(Branch::filter_by_branch_id(empty).first().exec(&mut client).await?.is_none());
    assert!(BranchParents::filter_by_branch_id(empty).first().exec(&mut client).await?.is_none());
    Ok(())
}

/// The server refuses to delete a branch with commits, so it never sends this, but the client takes the branch's
/// `BranchCommits` with it anyway. The commits themselves stay.
#[tokio::test]
async fn a_deleted_branch_takes_its_branch_commits() -> Result<(), anyhow::Error> {
    let Server { mut repo, feature, c3, .. } = server().await?;
    let mut client = client_db().await?;
    sync(&mut client, &mut repo).await?;

    let mut response = server_sync(&mut repo.db, client_revision(&mut client).await?).await?;
    response.deleted_branches = vec![feature];
    apply_sync_response(&mut client, response).await?;

    assert!(Branch::filter_by_branch_id(feature).first().exec(&mut client).await?.is_none());
    assert!(BranchParents::filter_by_branch_id(feature).first().exec(&mut client).await?.is_none());
    assert!(BranchCommits::filter_by_branch_id(feature).first().exec(&mut client).await?.is_none());
    assert!(Commit::filter_by_commit_id(c3).first().exec(&mut client).await?.is_some());
    // Other branches keep theirs
    assert_eq!(BranchCommits::filter_by_branch_id(repo.main).exec(&mut client).await?.len(), 2);
    assert_eq!(BranchParents::all().exec(&mut client).await?.len(), 1);
    Ok(())
}

#[tokio::test]
async fn a_deleted_commit_takes_its_branch_commits_and_changes() -> Result<(), anyhow::Error> {
    let Server { mut repo, c1, c2, .. } = server().await?;
    let mut client = client_db().await?;
    sync(&mut client, &mut repo).await?;
    let c2_root = repo.root_file_id(c2).await?;

    repo.delete_commit(c2).await?;
    let response = sync(&mut client, &mut repo).await?;
    assert_eq!(response.deleted_commits, [c2]);
    check_in_sync(&mut client, &mut repo).await?;

    assert!(Commit::filter_by_commit_id(c2).first().exec(&mut client).await?.is_none());
    assert!(BranchCommits::filter_by_commit_id(c2).first().exec(&mut client).await?.is_none());
    assert!(CommitChange::filter_by_commit_id(c2).first().exec(&mut client).await?.is_none());
    assert!(BranchCommits::filter_by_commit_id(c1).first().exec(&mut client).await?.is_some());
    // Its files stay, as they do on the server
    assert!(CommittedFile::filter_by_file_id(c2_root).first().exec(&mut client).await?.is_some());
    Ok(())
}

#[tokio::test]
async fn a_deleted_lock_is_removed() -> Result<(), anyhow::Error> {
    let Server { mut repo, lock, .. } = server().await?;
    let mut client = client_db().await?;
    sync(&mut client, &mut repo).await?;

    unlock(&mut repo, lock).await?;
    let response = sync(&mut client, &mut repo).await?;
    assert_eq!(response.deleted_locks, [lock]);
    check_in_sync(&mut client, &mut repo).await?;
    assert!(Lock::filter_by_lock_id(lock).first().exec(&mut client).await?.is_none());
    assert_eq!(Lock::all().exec(&mut client).await?.len(), 1);
    Ok(())
}

#[tokio::test]
async fn lock_rules_are_replaced_as_a_whole() -> Result<(), anyhow::Error> {
    let Server { mut repo, feature, rule1, rule2, .. } = server().await?;
    let main = repo.main;
    let mut client = client_db().await?;
    sync(&mut client, &mut repo).await?;

    delete_lock_rule(&mut repo, &rule1).await?;
    set_destinations(&mut repo, &rule2, &[feature]).await?;
    let rule3 = repo.lock_rule("*.wav", &[main, feature], &[]).await?;
    sync(&mut client, &mut repo).await?;
    check_in_sync(&mut client, &mut repo).await?;
    let mut rules = LockRule::all().exec(&mut client).await?.into_iter().map(|rule| rule.lock_rule_id.0).collect::<Vec<_>>();
    rules.sort();
    assert_eq!(rules, [rule2.0, rule3.0]);

    delete_lock_rule(&mut repo, &rule2).await?;
    delete_lock_rule(&mut repo, &rule3).await?;
    sync(&mut client, &mut repo).await?;
    check_in_sync(&mut client, &mut repo).await?;
    assert!(LockRule::all().exec(&mut client).await?.is_empty());
    assert!(LockRuleDestinations::all().exec(&mut client).await?.is_empty());
    Ok(())
}

#[tokio::test]
async fn applying_a_response_twice_gives_the_same_rows() -> Result<(), anyhow::Error> {
    let Server { mut repo, feature, empty, c1, c2, lock, rule1, .. } = server().await?;
    let mut client = client_db().await?;

    let first = server_sync(&mut repo.db, 0).await?;
    apply_sync_response(&mut client, first.clone()).await?;
    let once = rows(&mut client).await?;
    apply_sync_response(&mut client, first).await?;
    assert_eq!(rows(&mut client).await?, once);
    check_in_sync(&mut client, &mut repo).await?;

    // Upserts, deletions of every kind and changed lock rules
    rename_branch(&mut repo, feature, "renamed").await?;
    edit_message(&mut repo, c1, "Edited").await?;
    repo.delete_branch(empty).await?;
    repo.delete_commit(c2).await?;
    unlock(&mut repo, lock).await?;
    delete_lock_rule(&mut repo, &rule1).await?;
    repo.commit(feature, &Tree::new().file("new.txt", "new")).await?;
    let second = server_sync(&mut repo.db, client_revision(&mut client).await?).await?;
    apply_sync_response(&mut client, second.clone()).await?;
    let once = rows(&mut client).await?;
    apply_sync_response(&mut client, second).await?;
    assert_eq!(rows(&mut client).await?, once);
    check_in_sync(&mut client, &mut repo).await?;
    Ok(())
}

/// A response is applied in one transaction, so one that fails partway leaves the client as it was, at its old
/// revision, and the next sync asks for the same rows again.
#[tokio::test]
async fn a_response_that_fails_partway_changes_nothing() -> Result<(), anyhow::Error> {
    let Server { mut repo, feature, rule1, .. } = server().await?;
    let mut client = client_db().await?;
    sync(&mut client, &mut repo).await?;
    let before = rows(&mut client).await?;

    rename_branch(&mut repo, feature, "renamed").await?;
    repo.commit(feature, &Tree::new().file("new.txt", "new")).await?;
    let mut response = server_sync(&mut repo.db, client_revision(&mut client).await?).await?;
    // Lock rules are written last, and a rule twice clashes with itself
    let duplicate = response.lock_rules.iter().find(|rule| rule.lock_rule_id == rule1).unwrap().clone();
    response.lock_rules.push(duplicate);

    assert!(apply_sync_response(&mut client, response).await.is_err());
    assert_eq!(rows(&mut client).await?, before);

    sync(&mut client, &mut repo).await?;
    check_in_sync(&mut client, &mut repo).await?;
    Ok(())
}

/// Every client writes a commit's paths under its workspace folder, so a response with a path that would end up
/// outside it, or in its `.pvcs` folder, is refused whole, whatever the server accepted. `paths::check_path`'s own
/// tests cover which paths those are.
mod paths {
    use rstest::rstest;

    use super::*;

    /// Where in a response a path is.
    #[derive(Debug, Clone, Copy)]
    enum Place {
        CommittedFile,
        CommitChange,
        RenamedFrom,
        RenamedAndChangedFrom,
    }

    /// A client synced up to `main`'s first commit, and the response it's sent next, with `bad` put at `place`.
    async fn bad_response(place: Place, bad: &str) -> Result<(Db, SyncResponse), anyhow::Error> {
        let Server { mut repo, .. } = server().await?;
        let mut client = client_db().await?;
        sync(&mut client, &mut repo).await?;

        let main = repo.main;
        let commit = repo.commit(main, &Tree::new().file("a.txt", "a3").file("f.txt", "f")).await?;
        record_changes(&mut repo, commit, &["f.txt"]).await?;
        let mut response = server_sync(&mut repo.db, client_revision(&mut client).await?).await?;
        let committed_file = response.committed_files.iter_mut().find(|committed_file| committed_file.path == "f.txt").unwrap();
        let commit_change = response.commit_changes.iter_mut().find(|commit_change| commit_change.path == "f.txt").unwrap();
        match place {
            Place::CommittedFile => committed_file.path = rp(bad),
            Place::CommitChange => commit_change.path = rp(bad),
            Place::RenamedFrom => commit_change.change_type = CommitChangeType::Renamed { renamed_from: rp(bad) },
            Place::RenamedAndChangedFrom => commit_change.change_type = CommitChangeType::RenamedAndChanged { renamed_and_changed_from: rp(bad) },
        }
        Ok((client, response))
    }

    #[rstest]
    #[tokio::test]
    async fn a_response_with_a_path_out_of_the_workspace_changes_nothing(
        #[values(Place::CommittedFile, Place::CommitChange, Place::RenamedFrom, Place::RenamedAndChangedFrom)] place: Place,
        #[values("../outside.txt", "/etc/passwd", ".pvcs/db/pvcs.db", ".PVCS/workspace.db", "a\\..\\..\\x", "C:/x")] bad: &str,
    ) -> Result<(), anyhow::Error> {
        let (mut client, response) = bad_response(place, bad).await?;
        let before = rows(&mut client).await?;

        let err = apply_sync_response(&mut client, response).await.expect_err("refused");
        let expected = format!("The server sent a commit no workspace can have: The path {bad:?} can't be committed: ");
        assert!(err.to_string().starts_with(&expected), "{err}");
        assert_eq!(rows(&mut client).await?, before);
        Ok(())
    }

    /// The same response with nothing put in is applied, so it's the path that's refused.
    #[rstest]
    #[tokio::test]
    async fn the_same_response_with_a_good_path_is_applied(
        #[values(Place::CommittedFile, Place::CommitChange, Place::RenamedFrom, Place::RenamedAndChangedFrom)] place: Place,
    ) -> Result<(), anyhow::Error> {
        let (mut client, response) = bad_response(place, "dir/.pvcsignore").await?;
        apply_sync_response(&mut client, response).await?;
        Ok(())
    }
}

mod full_resync {
    use super::*;

    /// A client synced with [`server`], and the server after deleting the `empty` branch, commit `c2` and the lock,
    /// renaming `feature`, and pruning those deletions, so the client's next sync is a full resync.
    async fn pruned() -> Result<(Server, Db), anyhow::Error> {
        let mut server = server().await?;
        let mut client = client_db().await?;
        sync(&mut client, &mut server.repo).await?;

        let repo = &mut server.repo;
        repo.delete_branch(server.empty).await?;
        repo.delete_commit(server.c2).await?;
        unlock(repo, server.lock).await?;
        rename_branch(repo, server.feature, "renamed").await?;
        prune(repo).await?;
        Ok((server, client))
    }

    #[tokio::test]
    async fn removes_what_the_server_no_longer_has() -> Result<(), anyhow::Error> {
        let (Server { mut repo, empty, c2, lock, .. }, mut client) = pruned().await?;

        let response = sync(&mut client, &mut repo).await?;
        assert!(response.full_resync);
        assert_eq!(response.deleted_branches, [empty]);
        assert_eq!(response.deleted_commits, [c2]);
        assert_eq!(response.deleted_locks, [lock]);
        check_in_sync(&mut client, &mut repo).await?;
        Ok(())
    }

    /// Why `find_deleted_rows` is needed: the response itself lists no deletions, so applying it alone keeps them.
    #[tokio::test]
    async fn the_response_alone_lists_no_deletions() -> Result<(), anyhow::Error> {
        let (Server { mut repo, empty, c2, lock, .. }, mut client) = pruned().await?;

        let response = server_sync(&mut repo.db, client_revision(&mut client).await?).await?;
        assert!(response.full_resync);
        assert!(response.deleted_branches.is_empty() && response.deleted_commits.is_empty() && response.deleted_locks.is_empty());
        apply_sync_response(&mut client, response).await?;
        assert!(check_in_sync(&mut client, &mut repo).await.is_err());
        assert!(Branch::filter_by_branch_id(empty).first().exec(&mut client).await?.is_some());
        assert!(Commit::filter_by_commit_id(c2).first().exec(&mut client).await?.is_some());
        assert!(Lock::filter_by_lock_id(lock).first().exec(&mut client).await?.is_some());
        Ok(())
    }

    #[tokio::test]
    async fn lists_nothing_the_client_was_sent() -> Result<(), anyhow::Error> {
        let Server { mut repo, .. } = server().await?;
        let mut client = client_db().await?;
        sync(&mut client, &mut repo).await?;

        let mut response = server_sync(&mut repo.db, 0).await?;
        find_deleted_rows(&mut client, &mut response).await?;
        assert!(response.deleted_branches.is_empty());
        assert!(response.deleted_commits.is_empty());
        assert!(response.deleted_locks.is_empty());
        Ok(())
    }

    /// What it lists replaces what the response listed, so deletions the client never had aren't passed on.
    #[tokio::test]
    async fn lists_only_what_the_client_has() -> Result<(), anyhow::Error> {
        let Server { mut repo, empty, c2, lock, .. } = server().await?;
        repo.delete_branch(empty).await?;
        repo.delete_commit(c2).await?;
        unlock(&mut repo, lock).await?;
        let mut client = client_db().await?;

        let mut response = server_sync(&mut repo.db, 0).await?;
        assert_eq!(response.deleted_commits, [c2]);
        find_deleted_rows(&mut client, &mut response).await?;
        assert!(response.deleted_branches.is_empty());
        assert!(response.deleted_commits.is_empty());
        assert!(response.deleted_locks.is_empty());
        Ok(())
    }
}

/// Random server histories, synced at random points: after every sync the client has the server's rows.
mod random {
    use super::*;

    #[derive(Debug, Clone)]
    enum Step {
        /// A commit on a branch, with one of a few trees.
        Commit { branch: usize, tree: u8 },
        /// A branch from a branch, or from its latest commit if it has one.
        Branch { from: usize, from_commit: bool },
        /// Deletes a branch's latest commit, unless something blocks it.
        DeleteCommit { branch: usize },
        /// Deletes a branch, unless something blocks it.
        DeleteBranch { branch: usize },
        RenameBranch { branch: usize },
        EditMessage { branch: usize },
        /// Locks a new path on a branch for a workspace on another.
        Lock { destination: usize, holder: usize },
        /// Retains a lock with its holder branch's latest commit.
        RetainLock { lock: usize },
        Unlock { lock: usize },
        LockRule { branch: usize },
        ChangeLockRule { rule: usize, branch: usize },
        DeleteLockRule { rule: usize },
        Prune,
        Sync,
    }

    fn any_step() -> impl Strategy<Value = Step> {
        let index = || 0..8usize;
        prop_oneof![
            4 => (index(), 0..4u8).prop_map(|(branch, tree)| Step::Commit { branch, tree }),
            2 => (index(), any::<bool>()).prop_map(|(from, from_commit)| Step::Branch { from, from_commit }),
            3 => index().prop_map(|branch| Step::DeleteCommit { branch }),
            3 => index().prop_map(|branch| Step::DeleteBranch { branch }),
            1 => index().prop_map(|branch| Step::RenameBranch { branch }),
            1 => index().prop_map(|branch| Step::EditMessage { branch }),
            2 => (index(), index()).prop_map(|(destination, holder)| Step::Lock { destination, holder }),
            1 => index().prop_map(|lock| Step::RetainLock { lock }),
            2 => index().prop_map(|lock| Step::Unlock { lock }),
            1 => index().prop_map(|branch| Step::LockRule { branch }),
            1 => (index(), index()).prop_map(|(rule, branch)| Step::ChangeLockRule { rule, branch }),
            1 => index().prop_map(|rule| Step::DeleteLockRule { rule }),
            3 => Just(Step::Prune),
            5 => Just(Step::Sync),
        ]
    }

    fn tree(variant: u8) -> Tree {
        match variant {
            0 => Tree::new().file("a.txt", "a"),
            1 => Tree::new().file("a.txt", "a2").file("b/c.txt", "c"),
            2 => Tree::new().file("b/c.txt", "c2").dir("d"),
            _ => Tree::new().file("b", "now a file"),
        }
    }

    /// `items[index]`, wrapping, or `None` if there are none.
    fn pick<T: Clone>(items: &[T], index: usize) -> Option<T> {
        (!items.is_empty()).then(|| items[index % items.len()].clone())
    }

    async fn check(steps: Vec<Step>) -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let mut client = client_db().await?;
        let mut branches = vec![repo.main];
        let mut locks = vec![];
        let mut rules = vec![];
        let mut next_path = 0;

        for step in steps.into_iter().chain([Step::Sync]) {
            match step {
                Step::Commit { branch, tree: variant } => {
                    let branch = pick(&branches, branch).unwrap();
                    let commit_id = repo.commit(branch, &tree(variant)).await?;
                    record_changes(&mut repo, commit_id, &["a.txt"]).await?;
                },
                Step::Branch { from, from_commit } => {
                    let from = pick(&branches, from).unwrap();
                    let parent = match repo.latest_commit(from).await? {
                        Some(commit_id) if from_commit => Parent::Commit(commit_id),
                        _ => Parent::Branch(from),
                    };
                    let name = format!("branch{}", branches.len());
                    branches.push(repo.branch(&name, parent).await?);
                },
                Step::DeleteCommit { branch } => {
                    let branch = pick(&branches, branch).unwrap();
                    if let Some(commit_id) = repo.latest_commit(branch).await?
                        && commit_id.get_delete_blocker(&mut repo.db).await?.is_ok()
                    {
                        repo.delete_commit(commit_id).await?;
                    }
                },
                Step::DeleteBranch { branch } => {
                    let branch = pick(&branches, branch).unwrap();
                    if branch.get_delete_blocker(&mut repo.db).await?.is_ok() {
                        repo.delete_branch(branch).await?;
                        branches.retain(|kept| *kept != branch);
                    }
                },
                Step::RenameBranch { branch } => {
                    let branch = pick(&branches, branch).unwrap();
                    rename_branch(&mut repo, branch, &format!("renamed{next_path}")).await?;
                    next_path += 1;
                },
                Step::EditMessage { branch } => {
                    let branch = pick(&branches, branch).unwrap();
                    if let Some(commit_id) = repo.latest_commit(branch).await? {
                        edit_message(&mut repo, commit_id, &format!("Edited {next_path}")).await?;
                        next_path += 1;
                    }
                },
                Step::Lock { destination, holder } => {
                    let destination = pick(&branches, destination).unwrap();
                    let holder = pick(&branches, holder).unwrap();
                    locks.push((repo.lock(&format!("locked{next_path}.txt"), destination, holder).await?, holder));
                    next_path += 1;
                },
                Step::RetainLock { lock } => {
                    if let Some((lock_id, holder)) = pick(&locks, lock)
                        && let Some(commit_id) = repo.latest_commit(holder).await?
                    {
                        retain_lock(&mut repo, lock_id, commit_id).await?;
                    }
                },
                Step::Unlock { lock } => {
                    if let Some((lock_id, _)) = pick(&locks, lock) {
                        unlock(&mut repo, lock_id).await?;
                        locks.retain(|(kept, _)| *kept != lock_id);
                    }
                },
                Step::LockRule { branch } => {
                    let branch = pick(&branches, branch).unwrap();
                    rules.push(repo.lock_rule(&format!("*.{next_path}"), &[branch], &[]).await?);
                    next_path += 1;
                },
                Step::ChangeLockRule { rule, branch } => {
                    if let Some(rule) = pick(&rules, rule) {
                        let main = repo.main;
                        let branch = pick(&branches, branch).unwrap();
                        let destinations = if branch == main { vec![main] } else { vec![main, branch] };
                        set_destinations(&mut repo, &rule, &destinations).await?;
                    }
                },
                Step::DeleteLockRule { rule } => {
                    if let Some(rule) = pick(&rules, rule) {
                        delete_lock_rule(&mut repo, &rule).await?;
                        rules.retain(|kept| *kept != rule);
                    }
                },
                Step::Prune => prune(&mut repo).await?,
                Step::Sync => {
                    sync(&mut client, &mut repo).await?;
                    check_in_sync(&mut client, &mut repo).await?;
                },
            }
        }
        Ok(())
    }

    proptest! {
        // Each case makes a few commits, about 40 ms each in a debug build, so fewer cases than the default
        #![proptest_config(ProptestConfig::with_cases(64))]

        #[test]
        fn every_sync_leaves_the_client_with_the_servers_rows(steps in prop::collection::vec(any_step(), 0..32)) {
            let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build()?;
            if let Err(err) = runtime.block_on(check(steps)) {
                prop_assert!(false, "{err:#}");
            }
        }
    }
}

/// `recover_workspace`, which a sync runs before applying a response that deletes the commit the workspace works from,
/// or the commit it's merging from. What it makes of the pending changes after moving is `rebuild_pending`'s, tested in
/// the integration tests; these check that it's given the right commits, and that a merge it drops leaves its changes
/// pending.
mod recover_workspace {
    use super::*;
    use crate::{testing::TestWorkspace, workspace::op::pending::refresh_pending};

    #[tokio::test]
    async fn a_workspace_on_a_deleted_commit_moves_to_its_parent_and_keeps_its_files() -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&Tree::new().file("a.txt", "1").file("b.txt", "b").file("dir/x.txt", "x")).await?;
        let c1 = ws.working_commit().await?.unwrap();
        let tree = Tree::new().file("a.txt", "2").file("c.txt", "c").file("new/y.txt", "y");
        let c2 = ws.repo.commit(ws.repo.main, &tree).await?;
        ws.reset_to(Parent::Commit(c2)).await?;
        ws.write("d.txt", "d")?;
        refresh_pending(&ws.dir).await?;

        let mut response = server_sync(&mut ws.repo.db, 0).await?;
        response.deleted_commits = vec![c2];
        recover_workspace(&mut ws.repo.db.clone(), &ws.dir, &response).await?;

        assert_eq!(ws.workspace().await?.working_parent, Parent::Commit(c1));
        assert_eq!(ws.disk_tree()?, tree.file("d.txt", "d"));
        assert_eq!(ws.pending().await?, [
            "a.txt: Changed",
            "b.txt: Delete",
            "c.txt: Add",
            "d.txt: Add",
            "dir/: Delete",
            "dir/x.txt: Delete",
            "new/: Add",
            "new/y.txt: Add",
        ]);
        Ok(())
    }

    #[tokio::test]
    async fn a_sync_that_deletes_another_commit_changes_nothing() -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&Tree::new().file("a.txt", "1")).await?;
        let c1 = ws.working_commit().await?.unwrap();
        let feature = ws.repo.branch("feature", Parent::Commit(c1)).await?;
        let other = ws.repo.commit(feature, &Tree::new().file("a.txt", "2")).await?;
        ws.write("a.txt", "edited")?;
        refresh_pending(&ws.dir).await?;

        let mut response = server_sync(&mut ws.repo.db, 0).await?;
        response.deleted_commits = vec![other];
        recover_workspace(&mut ws.repo.db.clone(), &ws.dir, &response).await?;

        assert_eq!(ws.workspace().await?.working_parent, Parent::Commit(c1));
        assert_eq!(ws.pending().await?, ["a.txt: Changed"]);
        Ok(())
    }

    /// A merge dropped because a commit it depends on was deleted: what it merged becomes pending, folded into what was
    /// pending on top of it as a commit would take them, with nothing on disk touched. Each test checks the oracle
    /// agrees and that `refresh_pending` then changes nothing.
    mod with_a_merge {
        use rstest::rstest;

        use super::*;
        use crate::{
            client::merge::{KeepSide, apply_merge, resolve_conflicts},
            testing::TestWorkspace,
            workspace::op::pending::{refresh_pending, update_pending_file_to_be_committed},
        };

        /// Files and folders at three depths.
        fn base_tree() -> Tree {
            Tree::new()
                .file("a.txt", "a")
                .file("b/c.txt", "c")
                .file("b/d/e.txt", "e")
                .file("f.txt", "f")
        }

        /// The workspace's commit: the base tree and a file only it added, which the merge doesn't list.
        fn workspace_tree() -> Tree {
            base_tree().file("w.txt", "w")
        }

        /// The incoming commit: adds a file and a folder with a file and an empty folder in it, changes a file, and
        /// deletes a file and a folder.
        fn incoming_tree() -> Tree {
            base_tree()
                .file("n.txt", "n")
                .file("new/x.txt", "x")
                .dir("new/empty")
                .file("b/c.txt", "incoming")
                .without("f.txt")
                .without("b/d")
        }

        /// What `incoming_tree` merges once applied, which is pending once the merge is dropped with nothing changed
        /// since.
        const MERGED: [&str; 8] = ["b/c.txt: Changed", "b/d/: Delete", "b/d/e.txt: Delete", "f.txt: Delete", "n.txt: Add", "new/: Add", "new/empty/: Add", "new/x.txt: Add"];

        /// A workspace with the incoming tree's merge applied, and nothing pending. Gives the workspace's and the
        /// incoming commit.
        async fn applied() -> Result<(TestWorkspace, CommitId, CommitId), anyhow::Error> {
            let (mut ws, incoming) = TestWorkspace::merging(&base_tree(), &workspace_tree(), &incoming_tree()).await?;
            apply_merge(&ws.dir).await?;
            assert_eq!(ws.merged().await?, MERGED);
            assert!(ws.pending().await?.is_empty());
            let workspace = ws.working_commit().await?.unwrap();
            Ok((ws, workspace, incoming))
        }

        /// Runs `recover_workspace` for a sync that deletes `deleted`.
        async fn recover(ws: &mut TestWorkspace, deleted: &[CommitId]) -> Result<(), anyhow::Error> {
            let mut response = server_sync(&mut ws.repo.db, 0).await?;
            response.deleted_commits = deleted.to_vec();
            recover_workspace(&mut ws.repo.db.clone(), &ws.dir, &response).await
        }

        /// Recovers from a sync that deletes `deleted`, then checks the merge is gone, the workspace works from
        /// `working_commit`, the disk is as it was, `pending` is pending, the oracle agrees, and `refresh_pending` then
        /// changes nothing.
        async fn assert_recovered(ws: &mut TestWorkspace, deleted: &[CommitId], working_commit: CommitId, pending: &[&str]) -> Result<(), anyhow::Error> {
            let disk = ws.disk_tree()?;
            recover(ws, deleted).await?;
            assert_eq!(ws.active_merge().await?, None);
            assert_eq!(ws.workspace().await?.working_parent, Parent::Commit(working_commit));
            assert_eq!(ws.disk_tree()?, disk, "recovering changed the disk");
            assert_eq!(ws.pending().await?, pending);
            ws.check_disk().await?;
            refresh_pending(&ws.dir).await?;
            assert_eq!(ws.pending().await?, pending, "refresh_pending changed the pending files");
            Ok(())
        }

        #[tokio::test]
        async fn applied_with_nothing_changed_since() -> Result<(), anyhow::Error> {
            let (mut ws, workspace, incoming) = applied().await?;
            assert_recovered(&mut ws, &[incoming], workspace, &MERGED).await
        }

        /// A change made after the merge was applied, folded into what it merged.
        #[rstest]
        #[case::an_added_file_edited("n.txt edited", &["b/c.txt: Changed", "b/d/: Delete", "b/d/e.txt: Delete", "f.txt: Delete", "n.txt: Add", "new/: Add", "new/empty/: Add", "new/x.txt: Add"])]
        #[case::a_changed_file_edited("b/c.txt edited", &MERGED)]
        #[case::an_added_file_deleted("n.txt deleted", &["b/c.txt: Changed", "b/d/: Delete", "b/d/e.txt: Delete", "f.txt: Delete", "new/: Add", "new/empty/: Add", "new/x.txt: Add"])]
        #[case::a_changed_file_deleted("b/c.txt deleted", &["b/c.txt: Delete", "b/d/: Delete", "b/d/e.txt: Delete", "f.txt: Delete", "n.txt: Add", "new/: Add", "new/empty/: Add", "new/x.txt: Add"])]
        #[case::an_added_folder_deleted("new deleted", &["b/c.txt: Changed", "b/d/: Delete", "b/d/e.txt: Delete", "f.txt: Delete", "n.txt: Add"])]
        #[case::an_added_file_made_a_folder("n.txt made a folder", &["b/c.txt: Changed", "b/d/: Delete", "b/d/e.txt: Delete", "f.txt: Delete", "n.txt/: Add", "new/: Add", "new/empty/: Add", "new/x.txt: Add"])]
        #[case::an_added_folder_made_a_file("new made a file", &["b/c.txt: Changed", "b/d/: Delete", "b/d/e.txt: Delete", "f.txt: Delete", "n.txt: Add", "new: Add"])]
        #[case::a_file_added_in_an_added_folder("new/y.txt added", &["b/c.txt: Changed", "b/d/: Delete", "b/d/e.txt: Delete", "f.txt: Delete", "n.txt: Add", "new/: Add", "new/empty/: Add", "new/x.txt: Add", "new/y.txt: Add"])]
        #[case::a_deleted_file_written_again("f.txt written again", &["b/c.txt: Changed", "b/d/: Delete", "b/d/e.txt: Delete", "f.txt: Changed", "n.txt: Add", "new/: Add", "new/empty/: Add", "new/x.txt: Add"])]
        // The folder is back as committed, and what it held is still deleted unless it's back too
        #[case::a_deleted_folder_made_again("b/d made again", &["b/c.txt: Changed", "b/d/e.txt: Delete", "f.txt: Delete", "n.txt: Add", "new/: Add", "new/empty/: Add", "new/x.txt: Add"])]
        #[case::a_deleted_folder_made_again_with_what_it_held("b/d made again with e.txt", &["b/c.txt: Changed", "b/d/e.txt: Changed", "f.txt: Delete", "n.txt: Add", "new/: Add", "new/empty/: Add", "new/x.txt: Add"])]
        #[case::a_deleted_folder_made_a_file("b/d made a file", &["b/c.txt: Changed", "b/d: Changed", "b/d/e.txt: Delete", "f.txt: Delete", "n.txt: Add", "new/: Add", "new/empty/: Add", "new/x.txt: Add"])]
        #[case::a_committed_file_the_merge_left_edited("a.txt edited", &["a.txt: Changed", "b/c.txt: Changed", "b/d/: Delete", "b/d/e.txt: Delete", "f.txt: Delete", "n.txt: Add", "new/: Add", "new/empty/: Add", "new/x.txt: Add"])]
        // What the merge changed or deleted in it is deleted with it, and what it added in it is gone
        #[case::a_committed_folder_holding_merged_paths_deleted("b deleted", &["b/: Delete", "b/c.txt: Delete", "b/d/: Delete", "b/d/e.txt: Delete", "f.txt: Delete", "n.txt: Add", "new/: Add", "new/empty/: Add", "new/x.txt: Add"])]
        #[case::a_file_added("local.txt added", &["b/c.txt: Changed", "b/d/: Delete", "b/d/e.txt: Delete", "f.txt: Delete", "local.txt: Add", "n.txt: Add", "new/: Add", "new/empty/: Add", "new/x.txt: Add"])]
        #[tokio::test]
        async fn a_change_since(#[case] change: &str, #[case] pending: &[&str]) -> Result<(), anyhow::Error> {
            let (mut ws, workspace, incoming) = applied().await?;
            match change {
                "n.txt edited" => ws.write("n.txt", "local")?,
                "b/c.txt edited" => ws.write("b/c.txt", "local")?,
                "n.txt deleted" => ws.remove("n.txt")?,
                "b/c.txt deleted" => ws.remove("b/c.txt")?,
                "new deleted" => ws.remove("new")?,
                "n.txt made a folder" => {
                    ws.remove("n.txt")?;
                    ws.mkdir("n.txt")?;
                },
                "new made a file" => {
                    ws.remove("new")?;
                    ws.write("new", "local")?;
                },
                "new/y.txt added" => ws.write("new/y.txt", "y")?,
                "f.txt written again" => ws.write("f.txt", "local")?,
                "b/d made again" => ws.mkdir("b/d")?,
                "b/d made again with e.txt" => ws.write("b/d/e.txt", "e")?,
                "b/d made a file" => ws.write("b/d", "d")?,
                "a.txt edited" => ws.write("a.txt", "local")?,
                "b deleted" => ws.remove("b")?,
                "local.txt added" => ws.write("local.txt", "local")?,
                _ => unreachable!("{change}"),
            }
            refresh_pending(&ws.dir).await?;
            assert_recovered(&mut ws, &[incoming], workspace, pending).await
        }

        /// What's not to be committed stays so, and what the merge merged is to be committed.
        #[tokio::test]
        async fn a_change_not_to_be_committed() -> Result<(), anyhow::Error> {
            let (mut ws, workspace, incoming) = applied().await?;
            ws.write("a.txt", "local")?;
            ws.write("n.txt", "local")?;
            refresh_pending(&ws.dir).await?;
            update_pending_file_to_be_committed(&ws.dir, false, rp("a.txt")).await?;
            update_pending_file_to_be_committed(&ws.dir, false, rp("n.txt")).await?;
            assert_recovered(&mut ws, &[incoming], workspace, &[
                "a.txt: Changed (not to be committed)",
                "b/c.txt: Changed",
                "b/d/: Delete",
                "b/d/e.txt: Delete",
                "f.txt: Delete",
                "n.txt: Add (not to be committed)",
                "new/: Add",
                "new/empty/: Add",
                "new/x.txt: Add",
            ]).await
        }

        /// While resolving, only the resolved conflicts are merged, so only they become pending; the clean files were
        /// never written.
        #[rstest]
        #[case::keeping_incoming(KeepSide::Incoming)]
        #[case::keeping_the_workspaces(KeepSide::Workspace)]
        #[tokio::test]
        async fn while_resolving(#[case] resolution: KeepSide) -> Result<(), anyhow::Error> {
            let workspace_tree = workspace_tree().file("a.txt", "workspace");
            let (mut ws, incoming) = TestWorkspace::merging(&base_tree(), &workspace_tree, &incoming_tree().file("a.txt", "incoming")).await?;
            let workspace = ws.working_commit().await?.unwrap();
            resolve_conflicts(&ws.dir, &[rp("a.txt")], resolution).await?;
            assert_recovered(&mut ws, &[incoming], workspace, &["a.txt: Changed"]).await
        }

        /// A local edit the incoming file replaced is gone with the merge, as it would be once the merge was committed.
        #[tokio::test]
        async fn while_resolving_over_a_local_edit() -> Result<(), anyhow::Error> {
            let workspace_tree = workspace_tree().file("a.txt", "workspace");
            let (mut ws, incoming) = TestWorkspace::merging(&base_tree(), &workspace_tree, &incoming_tree().file("a.txt", "incoming")).await?;
            let workspace = ws.working_commit().await?.unwrap();
            ws.write("a.txt", "local")?;
            ws.write("w.txt", "local")?;
            refresh_pending(&ws.dir).await?;
            resolve_conflicts(&ws.dir, &[rp("a.txt")], KeepSide::Incoming).await?;
            assert_eq!(ws.pending().await?, ["w.txt: Changed"]);
            assert_recovered(&mut ws, &[incoming], workspace, &["a.txt: Changed", "w.txt: Changed"]).await?;
            assert_eq!(std::fs::read_to_string(ws.path("a.txt"))?, "incoming");
            Ok(())
        }

        /// The workspace's own commit deleted: the merge is dropped, as it was into that commit, and the pending changes
        /// are rebuilt against the commit the workspace moves to, by content.
        #[rstest]
        #[case::only_the_workspaces(false)]
        #[case::and_the_incoming_one(true)]
        #[tokio::test]
        async fn the_workspaces_commit_deleted(#[case] incoming_deleted: bool) -> Result<(), anyhow::Error> {
            let (mut ws, workspace, incoming) = applied().await?;
            let ancestor = Commit::get_by_commit_id(&mut ws.repo.db, workspace).await?.parent_commit_id.unwrap();
            ws.write("a.txt", "local")?;
            refresh_pending(&ws.dir).await?;
            let deleted = match incoming_deleted {
                true => vec![workspace, incoming],
                false => vec![workspace],
            };
            assert_recovered(&mut ws, &deleted, ancestor, &[
                "a.txt: Changed",
                "b/c.txt: Changed",
                "b/d/: Delete",
                "b/d/e.txt: Delete",
                "f.txt: Delete",
                "n.txt: Add",
                "new/: Add",
                "new/empty/: Add",
                "new/x.txt: Add",
                "w.txt: Add",
            ]).await
        }

        /// A sync that deletes neither commit leaves the merge as it is.
        #[tokio::test]
        async fn a_sync_that_deletes_another_commit_leaves_it() -> Result<(), anyhow::Error> {
            let (mut ws, workspace, _) = applied().await?;
            let feature = ws.repo.branch("feature", Parent::Commit(workspace)).await?;
            let other = ws.repo.commit(feature, &Tree::new().file("a.txt", "2")).await?;
            ws.write("n.txt", "local")?;
            refresh_pending(&ws.dir).await?;
            let active_merge = ws.active_merge().await?;
            recover(&mut ws, &[other]).await?;
            assert_eq!(ws.active_merge().await?, active_merge);
            assert_eq!(ws.pending().await?, ["n.txt: Changed"]);
            ws.check_disk().await?;
            Ok(())
        }

        /// A merged add an ignore rule matches was tracked only by the merge, so it's untracked without it, and stays on
        /// disk, whether the workspace moves or not.
        #[rstest]
        #[case::merging_from_a_deleted_commit(false)]
        #[case::the_workspaces_commit_deleted(true)]
        #[tokio::test]
        async fn an_added_file_an_ignore_rule_matches(#[case] moving: bool) -> Result<(), anyhow::Error> {
            let ancestor = base_tree().file(".pvcsignore", "*.log\nlogs/\n");
            let incoming = ancestor.clone().file("x.log", "x").file("logs/y.txt", "y").file("n.txt", "n");
            let (mut ws, incoming) = TestWorkspace::merging(&ancestor, &ancestor.clone().file("w.txt", "w"), &incoming).await?;
            let workspace = ws.working_commit().await?.unwrap();
            apply_merge(&ws.dir).await?;
            assert_eq!(ws.merged().await?, ["logs/: Add", "logs/y.txt: Add", "n.txt: Add", "x.log: Add"]);
            match moving {
                true => {
                    let parent = Commit::get_by_commit_id(&mut ws.repo.db, workspace).await?.parent_commit_id.unwrap();
                    assert_recovered(&mut ws, &[workspace], parent, &["n.txt: Add", "w.txt: Add"]).await
                },
                false => assert_recovered(&mut ws, &[incoming], workspace, &["n.txt: Add"]).await,
            }
        }
    }
}

/// `download_blobs`, which fetches the blobs a workspace doesn't have from the server's `/api/v1/blobs`, at most
/// `MAX_BLOBS_PER_REQUEST` to a request. The server answers each request with a frame (`Blob::encode_frame`) for each
/// blob it has of those asked for, and the client hashes each blob to know which it is.
///
/// Most tests answer from a mock server. Those about how the response arrives (in pieces, cut off, never finished)
/// answer from a bare TCP listener, which sends the body as the chunks of an HTTP/1.1 chunked response: the client
/// reads no piece of the body across two chunks, so the chunks are where its reads split.
mod download {
    use std::{collections::HashMap, time::Duration};

    use rstest::rstest;
    use serde::Deserialize;
    use serde_json::json;
    use tempfile::TempDir;
    use tokio::{
        io::{AsyncReadExt, AsyncWriteExt},
        net::TcpListener,
        task::JoinHandle,
    };
    use wiremock::{
        Mock, MockServer, Request, Respond, ResponseTemplate,
        matchers::{body_json, header, method, path},
    };

    use super::*;
    use crate::db::blob::MAX_BLOB_LEN;

    pub(super) const TOKEN: &str = "token";

    /// How long a test waits for something it expects to happen.
    const WAIT: Duration = Duration::from_secs(5);

    fn blob(bytes: impl Into<Vec<u8>>) -> Blob {
        let bytes = bytes.into();
        Blob { blob_id: BlobId::new(&bytes), bytes }
    }

    /// `count` different small blobs.
    fn blobs(count: usize) -> Vec<Blob> {
        (0..count).map(|i| blob(format!("blob {i}"))).collect()
    }

    fn ids<'a>(blobs: impl IntoIterator<Item = &'a Blob>) -> HashSet<BlobId> {
        blobs.into_iter().map(|blob| blob.blob_id).collect()
    }

    /// The response body that sends `blobs`, in that order.
    pub(super) fn frames<'a>(blobs: impl IntoIterator<Item = &'a Blob>) -> Vec<u8> {
        blobs.into_iter().flat_map(|blob| Blob::encode_frame(&blob.bytes)).collect()
    }

    /// What a blobs folder holds once it has `blobs` and nothing else, as [`blob_folder`] gives it.
    pub(super) fn stored<'a>(blobs: impl IntoIterator<Item = &'a Blob>) -> BlobFolder {
        let at_their_paths: BTreeMap<PathBuf, Vec<u8>> = blobs.into_iter().map(|blob| (blob.blob_id.path(), blob.bytes.clone())).collect();
        BlobFolder { files: at_their_paths.len(), at_their_paths }
    }

    /// A workspace folder. `download_blobs` uses only its blobs folder.
    struct Store {
        dir: TempDir,
    }

    impl Store {
        fn new() -> Result<Self, anyhow::Error> {
            crate::install_crypto_provider();
            Ok(Store { dir: tempfile::tempdir()? })
        }

        fn blobs_dir(&self) -> PathBuf {
            blobs_dir(self.dir.path())
        }

        async fn download<'a>(&self, url: &ServerUrl, blobs: impl IntoIterator<Item = &'a Blob>) -> Result<(), anyhow::Error> {
            download_blobs(url, TOKEN, self.dir.path(), ids(blobs)).await
        }

        /// What its blobs folder holds of `looking_for` (see [`blob_folder`]).
        fn contents<'a>(&self, looking_for: impl IntoIterator<Item = &'a Blob>) -> Result<BlobFolder, anyhow::Error> {
            blob_folder(self.dir.path(), looking_for)
        }
    }

    /// What a workspace's blobs folder holds, to compare with what [`stored`] gives for the blobs it should hold.
    ///
    /// The blobs are looked up at their paths rather than taken from the paths read back from the folder, which may
    /// be spelled differently: a path's folders are parts of a base64 ID, so two IDs can give folder names differing
    /// only in case (`-E` and `-e`), which a case-insensitive file system (Windows, macOS) takes as one folder, spelled
    /// as the first blob to make it spelled it.
    #[derive(Debug, PartialEq)]
    pub(super) struct BlobFolder {
        /// Each blob looked for that is there, by its path, with what the file at that path holds.
        at_their_paths: BTreeMap<PathBuf, Vec<u8>>,
        /// How many files the folder holds in all, so that one left anywhere else is seen too.
        files: usize,
    }

    impl BlobFolder {
        /// The same with the files' sizes in place of their bytes, which would fill the screen when large.
        #[cfg(unix)]
        pub(super) fn sizes(&self) -> (BTreeMap<&Path, usize>, usize) {
            (self.at_their_paths.iter().map(|(path, bytes)| (path.as_path(), bytes.len())).collect(), self.files)
        }
    }

    /// What a workspace's blobs folder holds of `looking_for`, the blobs that should be there and any a test checks are
    /// not (see [`BlobFolder`]).
    pub(super) fn blob_folder<'a>(workspace_dir: &Path, looking_for: impl IntoIterator<Item = &'a Blob>) -> Result<BlobFolder, anyhow::Error> {
        let root = blobs_dir(workspace_dir);
        let mut at_their_paths = BTreeMap::new();
        for blob in looking_for {
            let path = blob.blob_id.path();
            match std::fs::read(root.join(&path)) {
                Ok(bytes) => _ = at_their_paths.insert(path, bytes),
                Err(err) if err.kind() == std::io::ErrorKind::NotFound => {}
                Err(err) => return Err(err.into()),
            }
        }
        Ok(BlobFolder { at_their_paths, files: blob_files(workspace_dir)?.len() })
    }

    /// Every file in a workspace's blobs folder, by its path in the folder as read back from it, with what it holds.
    /// Only for comparing the folder with itself at another time: the paths may not be spelled as the blobs' IDs spell
    /// them (see [`BlobFolder`]), so to compare it with blobs, use [`blob_folder`].
    pub(super) fn blob_files(workspace_dir: &Path) -> Result<BTreeMap<PathBuf, Vec<u8>>, anyhow::Error> {
        let root = blobs_dir(workspace_dir);
        let mut contents = BTreeMap::new();
        if !root.try_exists()? {
            return Ok(contents);
        }
        let mut folders = vec![root.clone()];
        while let Some(folder) = folders.pop() {
            for entry in std::fs::read_dir(folder)? {
                let path = entry?.path();
                if path.is_dir() {
                    folders.push(path);
                } else {
                    contents.insert(path.strip_prefix(&root)?.to_path_buf(), std::fs::read(&path)?);
                }
            }
        }
        Ok(contents)
    }

    #[derive(Deserialize)]
    pub(super) struct BlobIdsArgs {
        pub(super) blob_ids: Vec<BlobId>,
    }

    /// Answers as the server does: a frame for each blob asked for that it has, in the order asked.
    pub(super) struct BlobServer(pub(super) HashMap<BlobId, Blob>);

    impl Respond for BlobServer {
        fn respond(&self, request: &Request) -> ResponseTemplate {
            let Ok(args) = serde_json::from_slice::<BlobIdsArgs>(&request.body) else {
                return ResponseTemplate::new(400);
            };
            ResponseTemplate::new(200).set_body_bytes(frames(args.blob_ids.iter().filter_map(|blob_id| self.0.get(blob_id))))
        }
    }

    /// The blobs request, as the client should send it.
    pub(super) fn blobs_request() -> wiremock::MockBuilder {
        Mock::given(method("POST")).and(path("/api/v1/blobs")).and(header("authorization", format!("Bearer {TOKEN}")))
    }

    /// A mock server that has `blobs`, and expects to be asked for them `requests` times.
    pub(super) async fn blob_server<'a>(blobs: impl IntoIterator<Item = &'a Blob>, requests: u64) -> MockServer {
        let server = MockServer::start().await;
        let blobs = blobs.into_iter().map(|blob| (blob.blob_id, blob.clone())).collect();
        blobs_request().respond_with(BlobServer(blobs)).expect(requests).mount(&server).await;
        server
    }

    /// A mock server answering one request for blobs with `response`, whatever was asked.
    async fn server_answering(response: ResponseTemplate) -> MockServer {
        let server = MockServer::start().await;
        blobs_request().respond_with(response).expect(1).mount(&server).await;
        server
    }

    pub(super) fn url(server: &MockServer) -> ServerUrl {
        ServerUrl::try_new(server.address().to_string()).unwrap()
    }

    /// The IDs each request to `server` asked for, in the order the requests came.
    async fn requested(server: &MockServer) -> Result<Vec<Vec<BlobId>>, anyhow::Error> {
        let requests = server.received_requests().await.ok_or_else(|| anyhow::anyhow!("requests aren't recorded"))?;
        requests.iter().map(|request| Ok(serde_json::from_slice::<BlobIdsArgs>(&request.body)?.blob_ids)).collect()
    }

    /// How a bare server's response ends.
    #[derive(Clone, Copy, Debug)]
    enum End {
        /// With the last chunk: the response is all there.
        Finished,
        /// With the connection closed before the last chunk, as when the server or the network goes away.
        CutOff,
        /// Never: the connection stays open with nothing more sent.
        Stalled,
    }

    /// Answers one request from a bare TCP listener with a 200 whose body is `chunks`, each sent as one chunk of a
    /// chunked response, then ends it as `end` says. Gives the server's URL, and a task that gives the request's body.
    async fn serve_chunks(
        chunks: Vec<Vec<u8>>,
        end: End,
    ) -> Result<(ServerUrl, JoinHandle<Result<Vec<u8>, anyhow::Error>>), anyhow::Error> {
        let listener = TcpListener::bind("127.0.0.1:0").await?;
        let url = ServerUrl::try_new(listener.local_addr()?.to_string())?;
        let task = tokio::spawn(async move {
            let (mut stream, _) = listener.accept().await?;
            let mut request = Vec::new();
            let mut buffer = [0; 4096];
            let mut read_more = async |request: &mut Vec<u8>| {
                let read = stream.read(&mut buffer).await?;
                anyhow::ensure!(read > 0, "the connection closed before the request ended");
                request.extend_from_slice(&buffer[..read]);
                Ok(())
            };
            let head_len = loop {
                if let Some(at) = request.windows(4).position(|window| window == b"\r\n\r\n") {
                    break at + 4;
                }
                read_more(&mut request).await?;
            };
            let body_len: usize = String::from_utf8(request[..head_len].to_vec())?
                .lines()
                .find_map(|line| {
                    let (name, value) = line.split_once(':')?;
                    name.eq_ignore_ascii_case("content-length").then(|| value.trim().parse().ok())?
                })
                .unwrap_or(0);
            while request.len() < head_len + body_len {
                read_more(&mut request).await?;
            }

            stream.write_all(b"HTTP/1.1 200 OK\r\ntransfer-encoding: chunked\r\nconnection: close\r\n\r\n").await?;
            for chunk in chunks {
                // An empty chunk would end the body.
                anyhow::ensure!(!chunk.is_empty(), "a test sent an empty chunk");
                stream.write_all(format!("{:x}\r\n", chunk.len()).as_bytes()).await?;
                stream.write_all(&chunk).await?;
                stream.write_all(b"\r\n").await?;
                stream.flush().await?;
            }
            match end {
                End::Finished => stream.write_all(b"0\r\n\r\n").await?,
                End::CutOff => {}
                End::Stalled => std::future::pending().await,
            }
            stream.shutdown().await?;
            Ok(request[head_len..].to_vec())
        });
        Ok((url, task))
    }

    /// `bytes` cut at each of `at` (in order, each within it), leaving out empty pieces.
    fn split(bytes: &[u8], at: &[usize]) -> Vec<Vec<u8>> {
        let mut pieces = Vec::new();
        let mut start = 0;
        for &end in at.iter().chain([&bytes.len()]) {
            if end > start {
                pieces.push(bytes[start..end].to_vec());
                start = end;
            }
        }
        pieces
    }

    #[tokio::test]
    async fn writes_each_blob_at_its_path() -> Result<(), anyhow::Error> {
        let store = Store::new()?;
        let (a, not_utf_8, empty) = (blob("first"), blob(vec![0xff, 0xfe, 0]), blob(""));
        let server = blob_server([&a, &not_utf_8, &empty], 1).await;

        store.download(&url(&server), [&a, &not_utf_8, &empty]).await?;
        assert_eq!(store.contents([&a, &not_utf_8, &empty])?, stored([&a, &not_utf_8, &empty]));
        server.verify().await;
        Ok(())
    }

    /// The IDs go as JSON, each as its 32 bytes, as JSON has no byte strings.
    #[tokio::test]
    async fn sends_the_ids_as_json() -> Result<(), anyhow::Error> {
        let store = Store::new()?;
        let a = blob("first");
        let server = MockServer::start().await;
        blobs_request()
            .and(body_json(json!({ "blob_ids": [blake3::hash(&a.bytes).as_bytes()] })))
            .respond_with(ResponseTemplate::new(200).set_body_bytes(frames([&a])))
            .expect(1)
            .mount(&server)
            .await;

        store.download(&url(&server), [&a]).await?;
        assert_eq!(store.contents([&a])?, stored([&a]));
        server.verify().await;
        Ok(())
    }

    /// The client knows each blob by its hash, so the order they come in doesn't matter.
    #[tokio::test]
    async fn the_blobs_can_come_in_any_order() -> Result<(), anyhow::Error> {
        let store = Store::new()?;
        let [a, b, c] = [blob("a"), blob("b"), blob("c")];
        let server = server_answering(ResponseTemplate::new(200).set_body_bytes(frames([&c, &a, &b]))).await;

        store.download(&url(&server), [&a, &b, &c]).await?;
        assert_eq!(store.contents([&a, &b, &c])?, stored([&a, &b, &c]));
        server.verify().await;
        Ok(())
    }

    #[tokio::test]
    async fn asks_for_nothing_when_given_nothing() -> Result<(), anyhow::Error> {
        let store = Store::new()?;
        let server = blob_server([], 0).await;

        store.download(&url(&server), []).await?;
        assert!(store.blobs_dir().is_dir());
        assert_eq!(store.contents([])?, stored([]));
        server.verify().await;
        Ok(())
    }

    /// Blobs the workspace has are never asked for.
    mod already_there {
        use super::*;

        #[tokio::test]
        async fn arent_asked_for() -> Result<(), anyhow::Error> {
            let store = Store::new()?;
            let [a, b, c] = [blob("a"), blob("b"), blob("c")];
            a.write(&store.blobs_dir())?;
            let server = blob_server([&a, &b, &c], 1).await;

            store.download(&url(&server), [&a, &b, &c]).await?;
            let requested = requested(&server).await?;
            assert_eq!(requested.len(), 1);
            assert_eq!(requested.concat().into_iter().collect::<HashSet<_>>(), ids([&b, &c]));
            assert_eq!(store.contents([&a, &b, &c])?, stored([&a, &b, &c]));
            server.verify().await;
            Ok(())
        }

        #[tokio::test]
        async fn so_with_all_of_them_there_nothing_is_asked() -> Result<(), anyhow::Error> {
            let store = Store::new()?;
            let [a, b] = [blob("a"), blob("b")];
            a.write(&store.blobs_dir())?;
            b.write(&store.blobs_dir())?;
            let server = blob_server([&a, &b], 0).await;

            store.download(&url(&server), [&a, &b]).await?;
            assert_eq!(store.contents([&a, &b])?, stored([&a, &b]));
            server.verify().await;
            Ok(())
        }

        /// Whether a blob is there is decided by a file being at its path, which is why a blob must never be left
        /// part-written there: a file at the path is taken as the blob, whatever it holds.
        #[tokio::test]
        async fn whatever_the_file_at_its_path_holds() -> Result<(), anyhow::Error> {
            let store = Store::new()?;
            let a = blob("a");
            let path = store.blobs_dir().join(a.blob_id.path());
            std::fs::create_dir_all(path.parent().unwrap())?;
            std::fs::write(&path, "something else")?;
            let server = blob_server([&a], 0).await;

            store.download(&url(&server), [&a]).await?;
            assert_eq!(std::fs::read(&path)?, b"something else");
            server.verify().await;
            Ok(())
        }
    }

    /// More than `MAX_BLOBS_PER_REQUEST` blobs are asked for in batches of at most that many, each blob once.
    mod batches {
        use super::*;

        #[rstest]
        #[case::one(1, &[1])]
        #[case::just_under(MAX_BLOBS_PER_REQUEST - 1, &[MAX_BLOBS_PER_REQUEST - 1])]
        #[case::exactly(MAX_BLOBS_PER_REQUEST, &[MAX_BLOBS_PER_REQUEST])]
        #[case::one_over(MAX_BLOBS_PER_REQUEST + 1, &[MAX_BLOBS_PER_REQUEST, 1])]
        #[case::two_and_a_bit(2 * MAX_BLOBS_PER_REQUEST + 1, &[MAX_BLOBS_PER_REQUEST, MAX_BLOBS_PER_REQUEST, 1])]
        #[tokio::test]
        async fn of_at_most_the_maximum(#[case] count: usize, #[case] batches: &[usize]) -> Result<(), anyhow::Error> {
            let store = Store::new()?;
            let blobs = blobs(count);
            let server = blob_server(&blobs, batches.len() as u64).await;

            store.download(&url(&server), &blobs).await?;
            let requested = requested(&server).await?;
            let mut sizes: Vec<usize> = requested.iter().map(Vec::len).collect();
            sizes.sort_unstable_by(|a, b| b.cmp(a));
            assert_eq!(sizes, batches);
            let asked: HashSet<BlobId> = requested.into_iter().flatten().collect();
            assert_eq!(asked, ids(&blobs), "each blob asked for once");
            assert_eq!(store.contents(&blobs)?, stored(&blobs));
            server.verify().await;
            Ok(())
        }

        /// Each batch's blobs are written as they arrive, so a batch that fails keeps the batches before it, and the
        /// next download asks only for the rest.
        #[tokio::test]
        async fn a_failed_batch_keeps_those_before_it() -> Result<(), anyhow::Error> {
            let store = Store::new()?;
            let blobs = blobs(MAX_BLOBS_PER_REQUEST + 5);
            let server = MockServer::start().await;
            let all: HashMap<BlobId, Blob> = blobs.iter().map(|blob| (blob.blob_id, blob.clone())).collect();
            blobs_request().respond_with(BlobServer(all)).up_to_n_times(1).expect(1).mount(&server).await;
            blobs_request().respond_with(ResponseTemplate::new(500)).expect(1).mount(&server).await;

            assert!(store.download(&url(&server), &blobs).await.is_err());
            let first = requested(&server).await?.remove(0);
            let written: Vec<&Blob> = blobs.iter().filter(|blob| first.contains(&blob.blob_id)).collect();
            assert_eq!(store.contents(&blobs)?, stored(written));
            server.verify().await;

            let rest: Vec<&Blob> = blobs.iter().filter(|blob| !first.contains(&blob.blob_id)).collect();
            assert_eq!(rest.len(), 5);
            let server = blob_server(&blobs, 1).await;
            store.download(&url(&server), &blobs).await?;
            assert_eq!(requested(&server).await?.concat().into_iter().collect::<HashSet<_>>(), ids(rest));
            assert_eq!(store.contents(&blobs)?, stored(&blobs));
            Ok(())
        }
    }

    /// An error status is an error naming it, and nothing is written, even with blobs in the body.
    #[rstest]
    #[tokio::test]
    async fn an_error_status_writes_nothing(#[values(400, 401, 403, 404, 500, 503)] status: u16) -> Result<(), anyhow::Error> {
        let store = Store::new()?;
        let a = blob("a");
        let server = server_answering(ResponseTemplate::new(status).set_body_bytes(frames([&a]))).await;

        let err = store.download(&url(&server), [&a]).await.unwrap_err();
        assert!(format!("{err:#}").contains(&status.to_string()), "{err:#}");
        assert_eq!(store.contents([&a])?, stored([]));
        server.verify().await;
        Ok(())
    }

    /// A response ending cleanly without some of the blobs asked for is an error saying how many, and the blobs it
    /// had are written.
    #[tokio::test]
    async fn blobs_the_server_doesnt_have_are_an_error() -> Result<(), anyhow::Error> {
        let store = Store::new()?;
        let [a, b, c] = [blob("a"), blob("b"), blob("c")];
        let server = blob_server([&a], 1).await;

        let err = store.download(&url(&server), [&a, &b, &c]).await.unwrap_err();
        assert_eq!(err.to_string(), "The server is missing 2 of the requested blobs");
        assert_eq!(store.contents([&a, &b, &c])?, stored([&a]));
        server.verify().await;
        Ok(())
    }

    /// However the response is split across reads, even inside a frame's header, the same blobs are written.
    mod split {
        use super::*;

        /// Three frames: `first` (13 bytes, ending at 13), the empty blob (8, ending at 21) and `second blob` (19,
        /// ending at 40).
        fn three() -> [Blob; 3] {
            [blob("first"), blob(""), blob("second blob")]
        }

        #[rstest]
        #[case::whole(vec![])]
        #[case::inside_the_first_header(vec![3])]
        #[case::inside_the_empty_blobs_header(vec![17])]
        #[case::inside_a_blob(vec![10])]
        #[case::between_frames(vec![13, 21])]
        #[case::inside_each_header(vec![1, 15, 28])]
        #[case::byte_by_byte((1..40).collect())]
        #[tokio::test]
        async fn writes_the_same_blobs(#[case] at: Vec<usize>) -> Result<(), anyhow::Error> {
            let store = Store::new()?;
            let blobs = three();
            let body = frames(&blobs);
            assert_eq!(body.len(), 40);
            let (url, server) = serve_chunks(split(&body, &at), End::Finished).await?;

            tokio::time::timeout(WAIT, store.download(&url, &blobs)).await??;
            assert_eq!(store.contents(&blobs)?, stored(&blobs));
            server.await??;
            Ok(())
        }

        proptest! {
            /// Any blobs, split anywhere.
            #[test]
            fn anywhere(
                contents in prop::collection::btree_set(prop::collection::vec(any::<u8>(), 0..64), 1..6),
                at in prop::collection::vec(any::<prop::sample::Index>(), 0..12),
            ) {
                let blobs: Vec<Blob> = contents.into_iter().map(blob).collect();
                let body = frames(&blobs);
                let mut at: Vec<usize> = at.iter().map(|index| index.index(body.len())).collect();
                at.sort_unstable();
                let runtime = tokio::runtime::Builder::new_current_thread().enable_all().build()?;
                let contents = runtime.block_on(async {
                    let store = Store::new()?;
                    let (url, server) = serve_chunks(split(&body, &at), End::Finished).await?;
                    tokio::time::timeout(WAIT, store.download(&url, &blobs)).await??;
                    server.await??;
                    store.contents(&blobs)
                }).map_err(|err| TestCaseError::fail(format!("{err:#}")))?;
                prop_assert_eq!(contents, stored(&blobs));
            }
        }
    }

    /// A response that stops partway through a blob, cleanly or with the connection cut, is an error. The whole blobs
    /// before it are written and nothing of that one, so the next download asks only for what's left.
    mod stopped {
        use super::*;

        fn three() -> [Blob; 3] {
            [blob("a"), blob("b"), blob("third blob")]
        }

        #[rstest]
        #[tokio::test]
        async fn partway_through_a_blob(
            #[values(End::Finished, End::CutOff)] end: End,
            // Into the last frame: inside its header, or two bytes into its blob.
            #[values(3, 10)]
            into_last: usize,
        ) -> Result<(), anyhow::Error> {
            let store = Store::new()?;
            let [a, b, c] = three();
            let body = frames([&a, &b, &c]);
            let cut = frames([&a, &b]).len() + into_last;
            let (bare, server) = serve_chunks(vec![body[..cut].to_vec()], end).await?;

            let err = tokio::time::timeout(WAIT, store.download(&bare, [&a, &b, &c])).await?.unwrap_err();
            if let End::Finished = end {
                assert_eq!(err.to_string(), "The blob download ended partway through a blob");
            }
            assert_eq!(store.contents([&a, &b, &c])?, stored([&a, &b]));
            server.await??;

            let server = blob_server([&a, &b, &c], 1).await;
            store.download(&url(&server), [&a, &b, &c]).await?;
            assert_eq!(requested(&server).await?, [vec![c.blob_id]]);
            assert_eq!(store.contents([&a, &b, &c])?, stored([&a, &b, &c]));
            Ok(())
        }

        /// Cut off between blobs, it's still an error (rather than the blobs not sent being missing from the server),
        /// and the blobs sent are written.
        #[tokio::test]
        async fn cut_off_between_blobs() -> Result<(), anyhow::Error> {
            let store = Store::new()?;
            let [a, b, c] = three();
            let (url, server) = serve_chunks(vec![frames([&a]), frames([&b])], End::CutOff).await?;

            let err = tokio::time::timeout(WAIT, store.download(&url, [&a, &b, &c])).await?.unwrap_err();
            assert!(!err.to_string().contains("missing"), "{err:#}");
            assert_eq!(store.contents([&a, &b, &c])?, stored([&a, &b]));
            server.await??;
            Ok(())
        }
    }

    /// A blob is known by its hash, so one the client didn't ask for, one asked for whose bytes changed on the way,
    /// and one sent twice all arrive as a blob that wasn't asked for. The download stops there, with an error: the
    /// blobs before it are written, and it isn't, under any ID.
    #[rstest]
    #[case::not_asked_for_first(vec![blob("x"), blob("a"), blob("b")], vec![])]
    #[case::not_asked_for_later(vec![blob("a"), blob("x"), blob("b")], vec![blob("a")])]
    #[case::changed_on_the_way(vec![blob("a"), blob("c")], vec![blob("a")])]
    #[case::sent_twice(vec![blob("a"), blob("a"), blob("b")], vec![blob("a")])]
    #[tokio::test]
    async fn a_blob_not_asked_for_stops_the_download(
        #[case] sent: Vec<Blob>,
        #[case] written: Vec<Blob>,
    ) -> Result<(), anyhow::Error> {
        let store = Store::new()?;
        // `c` is `b` with one bit changed.
        assert_eq!(b"b"[0] ^ 1, b"c"[0]);
        let [a, b] = [blob("a"), blob("b")];
        let server = server_answering(ResponseTemplate::new(200).set_body_bytes(frames(&sent))).await;

        let err = store.download(&url(&server), [&a, &b]).await.unwrap_err();
        assert!(err.to_string().contains("which wasn't requested, or was corrupted in transit"), "{err:#}");
        assert_eq!(store.contents(sent.iter().chain([&a, &b]))?, stored(&written));
        server.verify().await;
        Ok(())
    }

    /// A frame header claiming more than `MAX_BLOB_LEN` bytes ends the download with an error as soon as it arrives,
    /// rather than waiting for (and buffering) the bytes it claims. The blobs before it are written.
    #[rstest]
    #[tokio::test]
    async fn a_frame_claiming_more_than_a_blob_can_hold(
        #[values(MAX_BLOB_LEN as u64 + 1, u32::MAX as u64 + 1, u64::MAX)] claimed: u64,
        #[values(0, 100)] bytes_after: usize,
    ) -> Result<(), anyhow::Error> {
        let store = Store::new()?;
        let [a, b] = [blob("a"), blob("b")];
        let mut body = frames([&a]);
        body.extend_from_slice(&claimed.to_be_bytes());
        body.extend(std::iter::repeat_n(7, bytes_after));
        let (url, _server) = serve_chunks(vec![body], End::Stalled).await?;

        let err = tokio::time::timeout(WAIT, store.download(&url, [&a, &b])).await?.unwrap_err();
        assert!(err.to_string().contains(&format!("but a blob is at most {MAX_BLOB_LEN} bytes")), "{err:#}");
        assert_eq!(store.contents([&a, &b])?, stored([&a]));
        Ok(())
    }

    /// A blob written to its path only part-way, by a write cut short (a full disk, or the process ending), would be
    /// taken as the blob from then on (see `already_there`), so every file made from it would be wrong. A write that
    /// fails leaves nothing at the blob's path, and the next download fetches the blob again.
    #[cfg(unix)]
    #[tokio::test]
    async fn a_blob_write_cut_short_leaves_nothing_behind() -> Result<(), anyhow::Error> {
        let store = Store::new()?;
        let big = blob(vec![7; 1024 * 1024]);
        let server = blob_server([&big], 2).await;

        let result = with_file_size_limit(64 * 1024, store.download(&url(&server), [&big])).await?;
        let err = result.unwrap_err();
        assert!(format!("{err:#}").contains("os error"), "{err:#}");
        // Sizes rather than bytes, which would fill the screen.
        let contents = store.contents([&big])?;
        assert!(contents == stored([]), "{:?}", contents.sizes());

        store.download(&url(&server), [&big]).await?;
        let contents = store.contents([&big])?;
        assert!(contents == stored([&big]), "{:?}", contents.sizes());
        server.verify().await;
        Ok(())
    }

    /// Runs `future` with this process unable to write past `limit` bytes of any file: a write that would pass it
    /// writes up to it and then fails (`EFBIG`), as on a full disk. `SIGXFSZ`, which would end the process, is caught
    /// by a tokio signal listener instead, which stays for the rest of the process (as nothing reads it, the signal is
    /// dropped). The limit is process-wide, so this relies on nextest's process per test; it's taken away afterwards.
    #[cfg(unix)]
    async fn with_file_size_limit<T>(limit: u64, future: impl Future<Output = T>) -> Result<T, anyhow::Error> {
        use rustix::process::{getrlimit, setrlimit, Resource, Rlimit};
        use tokio::signal::unix::{signal, SignalKind};
        let _listener = signal(SignalKind::from_raw(rustix::process::Signal::XFSZ.as_raw()))?;
        let unlimited = getrlimit(Resource::Fsize);
        setrlimit(Resource::Fsize, Rlimit { current: Some(limit), maximum: unlimited.maximum })?;
        let output = future.await;
        setrlimit(Resource::Fsize, unlimited)?;
        Ok(output)
    }
}

/// `sync_db` as a whole, against a mock server that answers `/api/v1/sync` with a prepared response, one CBOR frame as
/// the server's `post_sync` streams it, and `/api/v1/blobs` from the blobs it's given. The parts are tested above; these
/// check how it puts them together: what it asks for, that it fetches the blobs before it writes any row (so a failed
/// download leaves the client at its revision, and the next sync tries again), that it works out a full resync's
/// deletions, and that it moves a workspace off what the sync deletes before those rows go.
///
/// Most responses come from a `TestRepo` as the server, read with `server_sync`. Those that delete what a workspace
/// works from are read from the workspace's own repository, which still has it, with the deletion put in, as the
/// workspace's commits must be the server's.
mod sync_db {
    use dioxus::fullstack::encode_stream_frame;
    use rstest::rstest;
    use serde_json::json;
    use tempfile::TempDir;
    use wiremock::{
        Mock, MockServer, ResponseTemplate,
        matchers::{body_json, header, method, path},
    };

    use super::{
        download::{BlobIdsArgs, BlobServer, TOKEN, blob_files, blob_folder, blobs_request, stored, url},
        *,
    };
    use crate::{
        client::merge::apply_merge,
        testing::{TestWorkspace, sync::sync_frame},
        workspace::op::pending::refresh_pending,
    };

    /// A folder for a client to sync into, with nothing in it yet.
    pub(super) struct Client {
        pub(super) dir: PathBuf,
        _temp_dir: TempDir,
    }

    impl Client {
        pub(super) fn new() -> Result<Self, anyhow::Error> {
            let temp_dir = tempfile::tempdir()?;
            Ok(Client { dir: temp_dir.path().to_path_buf(), _temp_dir: temp_dir })
        }

        /// The client's copy of the repository database, which its first sync makes.
        pub(super) async fn db(&self) -> Result<Db, anyhow::Error> {
            open_db(&self.dir).await
        }
    }

    /// The body the server sends for `response`: one CBOR frame.
    pub(super) fn frame(response: SyncResponse) -> ResponseTemplate {
        ResponseTemplate::new(200).set_body_bytes(sync_frame(response))
    }

    /// Mounts on `server` an answer, once, to a sync from a client at `since_revision`, sent as the client should send
    /// it. A sync asking for another revision gets a 404.
    pub(super) async fn answer_sync(server: &MockServer, since_revision: u64, response: ResponseTemplate) {
        Mock::given(method("POST"))
            .and(path("/api/v1/sync"))
            .and(header("authorization", format!("Bearer {TOKEN}")))
            .and(body_json(json!({ "since_revision": since_revision })))
            .respond_with(response)
            .up_to_n_times(1)
            .expect(1)
            .mount(server).await;
    }

    /// A mock server that answers a sync from a client at `since_revision` with `response`, then any requests for
    /// blobs from `blobs`.
    async fn sync_server(since_revision: u64, response: SyncResponse, blobs: &[Blob]) -> MockServer {
        let server = MockServer::start().await;
        answer_sync(&server, since_revision, frame(response)).await;
        let blobs = blobs.iter().map(|blob| (blob.blob_id, blob.clone())).collect();
        blobs_request().respond_with(BlobServer(blobs)).mount(&server).await;
        server
    }

    async fn sync(server: &MockServer, dir: &Path) -> Result<(), anyhow::Error> {
        crate::install_crypto_provider();
        sync_db(&url(server), TOKEN, dir).await
    }

    /// Syncs `client` from `repo`, through a mock server that expects the client to ask for what changed since
    /// `since_revision`, answers with what `repo` sends a client there, and has `repo`'s blobs. Gives the server, to
    /// see what else it was asked.
    pub(super) async fn sync_from(client: &Client, repo: &mut TestRepo, since_revision: u64) -> Result<MockServer, anyhow::Error> {
        let server = sync_server(since_revision, server_sync(&mut repo.db, since_revision).await?, &repo.blobs()).await;
        sync(&server, &client.dir).await?;
        server.verify().await;
        Ok(server)
    }

    /// The IDs each request for blobs asked for, in the order the requests came.
    pub(super) async fn blob_requests(server: &MockServer) -> Result<Vec<HashSet<BlobId>>, anyhow::Error> {
        let requests = server.received_requests().await.ok_or_else(|| anyhow::anyhow!("requests aren't recorded"))?;
        requests.iter()
            .filter(|request| request.url.path() == "/api/v1/blobs")
            .map(|request| Ok(serde_json::from_slice::<BlobIdsArgs>(&request.body)?.blob_ids.into_iter().collect()))
            .collect()
    }

    pub(super) fn ids(blobs: &[Blob]) -> HashSet<BlobId> {
        blobs.iter().map(|blob| blob.blob_id).collect()
    }

    /// Every table empty, as the first sync makes the client's database before it asks for anything.
    async fn no_rows() -> Result<BTreeMap<&'static str, Vec<String>>, anyhow::Error> {
        rows(&mut client_db().await?).await
    }

    #[tokio::test]
    async fn the_first_sync_makes_the_database_and_fetches_every_blob() -> Result<(), anyhow::Error> {
        let Server { mut repo, .. } = server().await?;
        let client = Client::new()?;
        assert!(!crate::paths::db_path(&client.dir).try_exists()?);

        let server = sync_from(&client, &mut repo, 0).await?;
        check_in_sync(&mut client.db().await?, &mut repo).await?;
        let blobs = repo.blobs();
        assert_eq!(blob_folder(&client.dir, &blobs)?, stored(&blobs));
        // All in one request, as there are fewer than a request can ask for
        assert_eq!(blob_requests(&server).await?, [ids(&repo.blobs())]);
        // The workspace is made after its first sync, so there's none to move off anything
        assert!(!workspace_db_path(&client.dir).try_exists()?);
        Ok(())
    }

    /// A server that deleted a branch, a commit and a lock before the client's first sync lists their deletions, though
    /// the client never had them, and there's no workspace yet to move off them.
    #[tokio::test]
    async fn the_first_sync_of_a_repository_with_deletions() -> Result<(), anyhow::Error> {
        let Server { mut repo, empty, c2, lock, .. } = server().await?;
        repo.delete_branch(empty).await?;
        repo.delete_commit(c2).await?;
        unlock(&mut repo, lock).await?;
        let response = server_sync(&mut repo.db, 0).await?;
        assert_eq!((response.deleted_branches, response.deleted_commits, response.deleted_locks), (vec![empty], vec![c2], vec![lock]));

        let client = Client::new()?;
        sync_from(&client, &mut repo, 0).await?;
        check_in_sync(&mut client.db().await?, &mut repo).await?;
        assert!(!workspace_db_path(&client.dir).try_exists()?);
        Ok(())
    }

    /// Each later sync asks for what changed since the revision the last one brought, and fetches only the blobs the
    /// client doesn't have: a file left as it was, or with the contents of one the client has, needs none.
    #[tokio::test]
    async fn a_later_sync_asks_for_what_changed_since_and_fetches_only_new_blobs() -> Result<(), anyhow::Error> {
        let Server { mut repo, feature, .. } = server().await?;
        let main = repo.main;
        let client = Client::new()?;
        sync_from(&client, &mut repo, 0).await?;
        let first = client_revision(&mut repo.db).await?;
        let had = ids(&repo.blobs());

        let tree = Tree::new().file("a.txt", "a2").file("b/c.txt", "c").file("b/d.txt", "d").file("copy.txt", "a").file("new.txt", "new");
        repo.commit(main, &tree).await?;
        repo.commit(feature, &Tree::new().file("a.txt", "feature")).await?;
        let new = &ids(&repo.blobs()) - &had;
        assert_eq!(new.len(), 2);
        let server = sync_from(&client, &mut repo, first).await?;
        assert_eq!(blob_requests(&server).await?, [new]);
        check_in_sync(&mut client.db().await?, &mut repo).await?;
        let blobs = repo.blobs();
        assert_eq!(blob_folder(&client.dir, &blobs)?, stored(&blobs));

        // And the next from there, with no new files
        let second = client_revision(&mut repo.db).await?;
        assert!(second > first);
        rename_branch(&mut repo, feature, "renamed").await?;
        let server = sync_from(&client, &mut repo, second).await?;
        assert!(blob_requests(&server).await?.is_empty());
        check_in_sync(&mut client.db().await?, &mut repo).await?;
        Ok(())
    }

    /// The second waits for the first, so it only asks for what changed since.
    #[tokio::test]
    async fn two_at_once_take_turns() -> Result<(), anyhow::Error> {
        let Server { mut repo, .. } = server().await?;
        let client = Client::new()?;
        let revision = client_revision(&mut repo.db).await?;
        let server = sync_server(0, server_sync(&mut repo.db, 0).await?, &repo.blobs()).await;
        answer_sync(&server, revision, frame(server_sync(&mut repo.db, revision).await?)).await;

        tokio::try_join!(sync(&server, &client.dir), sync(&server, &client.dir))?;
        server.verify().await;
        check_in_sync(&mut client.db().await?, &mut repo).await?;
        Ok(())
    }

    #[tokio::test]
    async fn a_sync_with_nothing_new_changes_nothing_and_fetches_no_blobs() -> Result<(), anyhow::Error> {
        let Server { mut repo, .. } = server().await?;
        let client = Client::new()?;
        sync_from(&client, &mut repo, 0).await?;
        let before = rows(&mut client.db().await?).await?;
        let blobs = blob_files(&client.dir)?;

        let revision = client_revision(&mut repo.db).await?;
        let server = sync_from(&client, &mut repo, revision).await?;
        assert!(blob_requests(&server).await?.is_empty());
        assert_eq!(rows(&mut client.db().await?).await?, before);
        assert_eq!(blob_files(&client.dir)?, blobs);
        Ok(())
    }

    /// A full resync lists no deletions, so the client works them out from what it has and wasn't sent. Every row comes
    /// again, but the client has their blobs.
    #[tokio::test]
    async fn a_full_resync_removes_what_the_server_no_longer_has() -> Result<(), anyhow::Error> {
        let Server { mut repo, feature, empty, c2, lock, .. } = server().await?;
        let client = Client::new()?;
        sync_from(&client, &mut repo, 0).await?;
        let revision = client_revision(&mut repo.db).await?;

        repo.delete_branch(empty).await?;
        repo.delete_commit(c2).await?;
        unlock(&mut repo, lock).await?;
        rename_branch(&mut repo, feature, "renamed").await?;
        prune(&mut repo).await?;
        let response = server_sync(&mut repo.db, revision).await?;
        assert!(response.full_resync && response.deleted_commits.is_empty());

        let server = sync_from(&client, &mut repo, revision).await?;
        assert!(blob_requests(&server).await?.is_empty());
        let mut db = client.db().await?;
        check_in_sync(&mut db, &mut repo).await?;
        assert!(Commit::filter_by_commit_id(c2).first().exec(&mut db).await?.is_none());
        Ok(())
    }

    /// Blobs are fetched before any row is written, so a sync whose download fails leaves the client at its revision,
    /// and the next one asks for the same rows and fetches the blobs again.
    #[rstest]
    #[case::the_first_sync(true)]
    #[case::a_later_sync(false)]
    #[tokio::test]
    async fn a_failed_blob_download_writes_no_rows(#[case] first: bool) -> Result<(), anyhow::Error> {
        let Server { mut repo, .. } = server().await?;
        let client = Client::new()?;
        let (since_revision, before) = match first {
            true => (0, no_rows().await?),
            false => {
                sync_from(&client, &mut repo, 0).await?;
                let main = repo.main;
                repo.commit(main, &Tree::new().file("new.txt", "new")).await?;
                (client_revision(&mut client.db().await?).await?, rows(&mut client.db().await?).await?)
            },
        };

        let server = MockServer::start().await;
        answer_sync(&server, since_revision, frame(server_sync(&mut repo.db, since_revision).await?)).await;
        blobs_request().respond_with(ResponseTemplate::new(500)).expect(1).mount(&server).await;
        let err = sync(&server, &client.dir).await.expect_err("the download failed");
        assert!(err.to_string().contains("500 Internal Server Error"), "{err}");
        server.verify().await;
        assert_eq!(rows(&mut client.db().await?).await?, before);

        sync_from(&client, &mut repo, since_revision).await?;
        check_in_sync(&mut client.db().await?, &mut repo).await?;
        let blobs = repo.blobs();
        assert_eq!(blob_folder(&client.dir, &blobs)?, stored(&blobs));
        Ok(())
    }

    /// A sync the server refuses gives the server's reason, writes nothing and asks for no blobs.
    #[rstest]
    #[tokio::test]
    async fn an_error_status_changes_nothing(#[values(400, 401, 403, 404, 500, 503)] status: u16) -> Result<(), anyhow::Error> {
        let Server { mut repo, feature, .. } = server().await?;
        let client = Client::new()?;
        sync_from(&client, &mut repo, 0).await?;
        let before = rows(&mut client.db().await?).await?;
        repo.commit(feature, &Tree::new().file("new.txt", "new")).await?;

        let revision = client_revision(&mut client.db().await?).await?;
        let server = MockServer::start().await;
        answer_sync(&server, revision, ResponseTemplate::new(status).set_body_json(json!({ "message": "Not now" }))).await;
        blobs_request().respond_with(ResponseTemplate::new(500)).expect(0).mount(&server).await;
        let err = sync(&server, &client.dir).await.expect_err("refused");
        assert_eq!(err.to_string(), "Not now");
        server.verify().await;
        assert_eq!(rows(&mut client.db().await?).await?, before);
        Ok(())
    }

    /// A body that isn't a sync response's frame is refused before anything is fetched or written.
    #[rstest]
    #[case::empty(vec![])]
    #[case::not_a_frame(b"not a frame".to_vec())]
    #[case::json(serde_json::to_vec(&json!({ "full_resync": false })).unwrap())]
    #[case::a_frame_of_something_else(encode_stream_frame::<u64, CborEncoding>(42).unwrap().to_vec())]
    #[tokio::test]
    async fn a_body_that_isnt_a_sync_response_changes_nothing(#[case] body: Vec<u8>) -> Result<(), anyhow::Error> {
        assert_refused(|_| body).await
    }

    /// The same for the frame of the response the server would send, cut short.
    #[rstest]
    #[case::to_its_header(2)]
    #[case::to_half(usize::MAX / 2)]
    #[case::by_a_byte(usize::MAX)]
    #[tokio::test]
    async fn a_sync_response_cut_short_changes_nothing(#[case] keep: usize) -> Result<(), anyhow::Error> {
        assert_refused(|frame| {
            let keep = match keep {
                usize::MAX => frame.len() - 1,
                half if half == usize::MAX / 2 => frame.len() / 2,
                keep => keep,
            };
            frame[..keep].to_vec()
        }).await
    }

    /// Answers a client's sync, after a first one, with `body` made from the frame the server would send, and checks
    /// it's refused as a response that can't be decoded, with nothing written and no blobs asked for.
    async fn assert_refused(body: impl FnOnce(&[u8]) -> Vec<u8>) -> Result<(), anyhow::Error> {
        let Server { mut repo, feature, .. } = server().await?;
        let client = Client::new()?;
        sync_from(&client, &mut repo, 0).await?;
        let before = rows(&mut client.db().await?).await?;
        repo.commit(feature, &Tree::new().file("new.txt", "new")).await?;

        let revision = client_revision(&mut client.db().await?).await?;
        let response = server_sync(&mut repo.db, revision).await?;
        let frame = sync_frame(response);
        let server = MockServer::start().await;
        answer_sync(&server, revision, ResponseTemplate::new(200).set_body_bytes(body(&frame))).await;
        blobs_request().respond_with(ResponseTemplate::new(500)).expect(0).mount(&server).await;
        let err = sync(&server, &client.dir).await.expect_err("refused");
        assert_eq!(err.to_string(), "Failed to decode sync response");
        server.verify().await;
        assert_eq!(rows(&mut client.db().await?).await?, before);
        Ok(())
    }

    /// What a server sends a workspace once it has deleted `commits` and `branches`: read from the workspace's own
    /// repository at its revision (so nothing else is new), a revision on, with the deletions listed.
    async fn deleting(ws: &mut TestWorkspace, commits: &[CommitId], branches: &[BranchId]) -> Result<(u64, SyncResponse), anyhow::Error> {
        let since_revision = client_revision(&mut ws.repo.db).await?;
        let mut response = server_sync(&mut ws.repo.db, since_revision).await?;
        response.repository.revision += 1;
        response.deleted_commits = commits.to_vec();
        response.deleted_branches = branches.to_vec();
        Ok((since_revision, response))
    }

    /// What a server sends a workspace once it has deleted `deleted` and forgotten the deletion since: a full resync,
    /// with every row but the commit's, and no deletions listed.
    async fn resync_without(ws: &mut TestWorkspace, deleted: CommitId) -> Result<(u64, SyncResponse), anyhow::Error> {
        let since_revision = client_revision(&mut ws.repo.db).await?;
        let mut response = server_sync(&mut ws.repo.db, 0).await?;
        response.full_resync = true;
        response.repository.revision += 1;
        response.repository.pruned_revision = response.repository.revision;
        response.commits.retain(|commit| commit.commit_id != deleted);
        response.branch_commits.retain(|branch_commit| branch_commit.commit_id != deleted);
        response.commit_changes.retain(|commit_change| commit_change.commit_id != deleted);
        Ok((since_revision, response))
    }

    /// Syncs a workspace with `response`, from a mock server that expects it to ask for what changed since
    /// `since_revision`. The workspace has every blob.
    async fn sync_workspace(ws: &TestWorkspace, since_revision: u64, response: SyncResponse) -> Result<(), anyhow::Error> {
        let server = sync_server(since_revision, response, &[]).await;
        let result = sync(&server, &ws.dir).await;
        server.verify().await;
        assert!(blob_requests(&server).await?.is_empty());
        result
    }

    /// The workspace's files are kept, as changes on top of the commit it moves to.
    #[rstest]
    #[case::listed_by_the_server(false)]
    #[case::found_by_a_full_resync(true)]
    #[tokio::test]
    async fn a_workspace_on_a_deleted_commit_moves_to_its_parent(#[case] full_resync: bool) -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&Tree::new().file("a.txt", "1").file("b.txt", "b")).await?;
        let c1 = ws.working_commit().await?.unwrap();
        let tree = Tree::new().file("a.txt", "2").file("c.txt", "c");
        let c2 = ws.repo.commit(ws.repo.main, &tree).await?;
        ws.reset_to(Parent::Commit(c2)).await?;
        ws.write("d.txt", "d")?;
        refresh_pending(&ws.dir).await?;

        let (since_revision, response) = match full_resync {
            false => deleting(&mut ws, &[c2], &[]).await?,
            true => resync_without(&mut ws, c2).await?,
        };
        sync_workspace(&ws, since_revision, response).await?;

        assert_eq!(ws.workspace().await?.working_parent, Parent::Commit(c1));
        assert_eq!(ws.disk_tree()?, tree.file("d.txt", "d"));
        assert_eq!(ws.pending().await?, ["a.txt: Changed", "b.txt: Delete", "c.txt: Add", "d.txt: Add"]);
        ws.check_disk().await?;
        assert!(Commit::filter_by_commit_id(c2).first().exec(&mut ws.repo.db).await?.is_none());
        assert_eq!(client_revision(&mut ws.repo.db).await?, since_revision + 1);
        Ok(())
    }

    /// A workspace on a deleted branch with no commits moves to what the branch was made from, and on from there if that
    /// was deleted too.
    #[rstest]
    #[case::made_from_a_commit(false)]
    #[case::made_from_a_commit_deleted_too(true)]
    #[tokio::test]
    async fn a_workspace_on_a_deleted_branch_moves_to_what_it_was_made_from(#[case] commit_deleted: bool) -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&Tree::new().file("a.txt", "1")).await?;
        let c1 = ws.working_commit().await?.unwrap();
        let c2 = ws.repo.commit(ws.repo.main, &Tree::new().file("a.txt", "2")).await?;
        let feature = ws.repo.branch("feature", Parent::Commit(c2)).await?;
        ws.reset_to(Parent::Branch(feature)).await?;
        ws.write("b.txt", "b")?;
        refresh_pending(&ws.dir).await?;

        let deleted_commits = if commit_deleted { vec![c2] } else { vec![] };
        let (since_revision, response) = deleting(&mut ws, &deleted_commits, &[feature]).await?;
        sync_workspace(&ws, since_revision, response).await?;

        let (working_parent, pending) = match commit_deleted {
            false => (Parent::Commit(c2), vec!["b.txt: Add"]),
            true => (Parent::Commit(c1), vec!["a.txt: Changed", "b.txt: Add"]),
        };
        assert_eq!(ws.workspace().await?.working_parent, working_parent);
        assert_eq!(ws.disk_tree()?, Tree::new().file("a.txt", "2").file("b.txt", "b"));
        assert_eq!(ws.pending().await?, pending);
        ws.check_disk().await?;
        assert!(Branch::filter_by_branch_id(feature).first().exec(&mut ws.repo.db).await?.is_none());
        Ok(())
    }

    /// Nothing on disk is touched, and what the merge merged becomes pending.
    #[tokio::test]
    async fn a_merge_from_a_deleted_commit_is_dropped() -> Result<(), anyhow::Error> {
        let base = Tree::new().file("a.txt", "a").file("b.txt", "b");
        let incoming_tree = base.clone().file("a.txt", "incoming").file("n.txt", "n").without("b.txt");
        let (mut ws, incoming) = TestWorkspace::merging(&base, &base.clone().file("w.txt", "w"), &incoming_tree).await?;
        let workspace = ws.working_commit().await?.unwrap();
        apply_merge(&ws.dir).await?;
        assert_eq!(ws.merged().await?, ["a.txt: Changed", "b.txt: Delete", "n.txt: Add"]);
        let disk = ws.disk_tree()?;

        let (since_revision, response) = deleting(&mut ws, &[incoming], &[]).await?;
        sync_workspace(&ws, since_revision, response).await?;

        assert_eq!(ws.active_merge().await?, None);
        assert_eq!(ws.workspace().await?.working_parent, Parent::Commit(workspace));
        assert_eq!(ws.disk_tree()?, disk);
        assert_eq!(ws.pending().await?, ["a.txt: Changed", "b.txt: Delete", "n.txt: Add"]);
        ws.check_disk().await?;
        assert!(Commit::filter_by_commit_id(incoming).first().exec(&mut ws.repo.db).await?.is_none());
        Ok(())
    }

    /// A workspace whose pending changes can't be rebuilt against the commit it moves to (here a folder only the deleted
    /// commit has holds a name that isn't UTF-8, which recording it as added refuses) stays where it was, with its
    /// pending changes as they were and nothing written, so the next sync, sent the same deletion, moves it again. It
    /// used to be left moved, with its pending changes deleted, and the next sync, finding it on a commit that
    /// survives, didn't rebuild them.
    #[cfg(target_os = "linux")]
    #[tokio::test]
    async fn a_move_that_fails_is_made_again_by_the_next_sync() -> Result<(), anyhow::Error> {
        use std::{ffi::OsStr, os::unix::ffi::OsStrExt};

        use crate::workspace::op::pending::update_pending_file_to_be_committed;

        let mut ws = TestWorkspace::with_tree(&Tree::new().file("a.txt", "1").file("b.txt", "b")).await?;
        let c1 = ws.working_commit().await?.unwrap();
        let c2 = ws.repo.commit(ws.repo.main, &Tree::new().file("a.txt", "2").file("new/y.txt", "y")).await?;
        ws.reset_to(Parent::Commit(c2)).await?;
        ws.write("a.txt", "local")?;
        ws.write("d.txt", "d")?;
        refresh_pending(&ws.dir).await?;
        update_pending_file_to_be_committed(&ws.dir, false, rp("d.txt")).await?;
        let pending = ws.pending().await?;
        assert_eq!(pending, ["a.txt: Changed", "d.txt: Add (not to be committed)"]);
        let bad = ws.path("new").join(OsStr::from_bytes(b"bad\xff"));
        std::fs::write(&bad, "bad")?;
        let rows_before = rows(&mut ws.repo.db).await?;

        let (since_revision, response) = deleting(&mut ws, &[c2], &[]).await?;
        let err = sync_workspace(&ws, since_revision, response.clone()).await.expect_err("can't be rebuilt");
        assert!(err.to_string().contains("isn't valid UTF-8"), "{err}");
        assert_eq!(ws.workspace().await?.working_parent, Parent::Commit(c2));
        assert_eq!(ws.pending().await?, pending);
        assert_eq!(rows(&mut ws.repo.db).await?, rows_before);

        std::fs::remove_file(&bad)?;
        sync_workspace(&ws, since_revision, response).await?;
        assert_eq!(ws.workspace().await?.working_parent, Parent::Commit(c1));
        assert_eq!(ws.pending().await?, [
            "a.txt: Changed",
            "b.txt: Delete",
            "d.txt: Add (not to be committed)",
            "new/: Add",
            "new/y.txt: Add",
        ]);
        ws.check_disk().await?;
        Ok(())
    }

    /// A workspace that can't be moved off what a sync deletes (here a branch with nothing to fall back to) fails the
    /// sync before any row is written, so the next sync tries again.
    #[tokio::test]
    async fn a_workspace_that_cant_be_moved_fails_the_sync_with_nothing_written() -> Result<(), anyhow::Error> {
        let mut ws = TestWorkspace::new().await?;
        let main = ws.repo.main;
        assert_eq!(ws.workspace().await?.working_parent, Parent::Branch(main));
        let other = ws.repo.branch("other", Parent::Branch(main)).await?;
        let before = rows(&mut ws.repo.db).await?;

        let (since_revision, mut response) = deleting(&mut ws, &[], &[main]).await?;
        // Something new to write, besides the deletion
        let mut renamed = Branch::get_by_branch_id(&mut ws.repo.db, other).await?;
        renamed.name = "renamed".to_string();
        renamed.revision = response.repository.revision;
        response.branches.push(renamed);
        let err = sync_workspace(&ws, since_revision, response).await.expect_err("can't be moved");
        assert!(err.to_string().ends_with("was deleted and has no parent to fall back to"), "{err}");

        assert_eq!(rows(&mut ws.repo.db).await?, before);
        assert_eq!(ws.workspace().await?.working_parent, Parent::Branch(main));
        Ok(())
    }
}

/// `open_and_update_db`, which most operations call to open the client's copy of the repository: it asks the server
/// for its revision, and syncs first only when the server's is newer than the client's.
mod open_and_update_db {
    use rstest::rstest;
    use wiremock::{
        Mock, MockServer, ResponseTemplate,
        matchers::{header, method, path},
    };

    use super::{
        download::{BlobServer, TOKEN, blob_files, blob_folder, blobs_request, stored, url},
        sync_db::{Client, answer_sync, blob_requests, frame, ids, sync_from},
        *,
    };
    use crate::workspace::op::shouldupdatedb::open_and_update_db;

    /// Mounts on `server` an answer, once, to a request for its revision sent with `TOKEN` as the bearer.
    async fn answer_revision(server: &MockServer, response: ResponseTemplate) {
        Mock::given(method("GET"))
            .and(path("/api/v1/revision"))
            .and(header("authorization", format!("Bearer {TOKEN}")))
            .respond_with(response)
            .expect(1)
            .mount(server).await;
    }

    fn revision_is(revision: u64) -> ResponseTemplate {
        ResponseTemplate::new(200).set_body_string(revision.to_string())
    }

    /// A mock server whose revision is `revision`, that expects no sync and no request for blobs.
    async fn server_at(revision: u64) -> MockServer {
        let server = MockServer::start().await;
        answer_revision(&server, revision_is(revision)).await;
        expect_no_sync(&server).await;
        server
    }

    async fn expect_no_sync(server: &MockServer) {
        Mock::given(path("/api/v1/sync")).respond_with(ResponseTemplate::new(500)).expect(0).mount(server).await;
        blobs_request().respond_with(ResponseTemplate::new(500)).expect(0).mount(server).await;
    }

    async fn open_and_update(server: &MockServer, client: &Client) -> Result<Db, anyhow::Error> {
        crate::install_crypto_provider();
        open_and_update_db(&url(server), &TOKEN.to_owned(), &client.dir).await
    }

    /// A client synced with `server()`'s repository, which the server has since added a commit to. Gives the client's
    /// revision and the blobs the commit added.
    async fn behind() -> Result<(Client, TestRepo, u64, HashSet<BlobId>), anyhow::Error> {
        let Server { mut repo, feature, .. } = server().await?;
        let client = Client::new()?;
        sync_from(&client, &mut repo, 0).await?;
        let revision = client_revision(&mut client.db().await?).await?;
        let had = ids(&repo.blobs());
        repo.commit(feature, &Tree::new().file("a.txt", "a").file("new.txt", "new")).await?;
        let new = &ids(&repo.blobs()) - &had;
        Ok((client, repo, revision, new))
    }

    /// The database it gives has what the sync brought, whatever revision the server says it's at, so long as it's
    /// newer than the client's.
    #[rstest]
    #[case::one_newer(1)]
    #[case::the_repositorys(0)]
    #[case::far_newer(u64::MAX)]
    #[tokio::test]
    async fn a_newer_server_is_synced_from_the_clients_revision(#[case] ahead: u64) -> Result<(), anyhow::Error> {
        let (client, mut repo, revision, new) = behind().await?;
        let server_revision = match ahead {
            0 => client_revision(&mut repo.db).await?,
            ahead => revision.saturating_add(ahead),
        };
        assert!(server_revision > revision);
        let server = MockServer::start().await;
        answer_revision(&server, revision_is(server_revision)).await;
        answer_sync(&server, revision, frame(server_sync(&mut repo.db, revision).await?)).await;
        let blobs = repo.blobs().iter().map(|blob| (blob.blob_id, blob.clone())).collect();
        blobs_request().respond_with(BlobServer(blobs)).mount(&server).await;

        let mut db = open_and_update(&server, &client).await?;

        check_in_sync(&mut db, &mut repo).await?;
        assert_eq!(blob_requests(&server).await?, [new]);
        let blobs = repo.blobs();
        assert_eq!(blob_folder(&client.dir, &blobs)?, stored(&blobs));
        server.verify().await;
        Ok(())
    }

    /// A server at the client's revision, or one behind it (one restored from a backup, say), has nothing to sync: the
    /// database is opened as it is.
    #[rstest]
    #[case::the_same(0)]
    #[case::one_older(1)]
    #[case::at_zero(u64::MAX)]
    #[tokio::test]
    async fn a_server_that_is_not_newer_is_not_synced(#[case] behind_by: u64) -> Result<(), anyhow::Error> {
        let (client, _repo, revision, _) = behind().await?;
        let before = rows(&mut client.db().await?).await?;
        let blobs = blob_files(&client.dir)?;
        let server = server_at(revision.saturating_sub(behind_by)).await;

        let mut db = open_and_update(&server, &client).await?;

        assert_eq!(rows(&mut db).await?, before);
        assert_eq!(blob_files(&client.dir)?, blobs);
        server.verify().await;
        Ok(())
    }

    #[rstest]
    #[tokio::test]
    async fn a_refused_revision_request_is_an_error_and_syncs_nothing(#[values(401, 403, 404, 500, 503)] status: u16) -> Result<(), anyhow::Error> {
        let (client, _repo, _, _) = behind().await?;
        let before = rows(&mut client.db().await?).await?;
        let server = MockServer::start().await;
        answer_revision(&server, ResponseTemplate::new(status).set_body_string("7")).await;
        expect_no_sync(&server).await;

        let err = open_and_update(&server, &client).await.expect_err("refused");
        let status = reqwest::StatusCode::from_u16(status)?;
        assert!(err.to_string().ends_with(&format!("({status}) for url (http://{}/api/v1/revision)", server.address())), "{err}");
        assert_eq!(rows(&mut client.db().await?).await?, before);
        server.verify().await;
        Ok(())
    }

    #[rstest]
    #[case::empty("")]
    #[case::negative("-1")]
    #[case::a_string("\"7\"")]
    #[case::not_json("<html></html>")]
    #[tokio::test]
    async fn a_revision_that_is_not_a_number_is_an_error_and_syncs_nothing(#[case] body: &str) -> Result<(), anyhow::Error> {
        let (client, _repo, _, _) = behind().await?;
        let server = MockServer::start().await;
        answer_revision(&server, ResponseTemplate::new(200).set_body_string(body)).await;
        expect_no_sync(&server).await;

        let err = open_and_update(&server, &client).await.expect_err("not a revision");
        assert!(err.downcast_ref::<reqwest::Error>().is_some_and(reqwest::Error::is_decode), "{err:#}");
        server.verify().await;
        Ok(())
    }

    /// A newer server whose sync fails gives the sync's error, rather than the database as it was.
    #[tokio::test]
    async fn a_failed_sync_is_an_error() -> Result<(), anyhow::Error> {
        let (client, mut repo, revision, _) = behind().await?;
        let before = rows(&mut client.db().await?).await?;
        let server = MockServer::start().await;
        answer_revision(&server, revision_is(client_revision(&mut repo.db).await?)).await;
        answer_sync(&server, revision, ResponseTemplate::new(500)).await;
        blobs_request().respond_with(ResponseTemplate::new(500)).expect(0).mount(&server).await;

        let err = open_and_update(&server, &client).await.expect_err("the sync failed");
        assert_eq!(err.to_string(), format!("HTTP status 500 Internal Server Error for url (http://{}/api/v1/sync)", server.address()));
        assert_eq!(rows(&mut client.db().await?).await?, before);
        server.verify().await;
        Ok(())
    }

    /// A folder that was never synced has no database to open: it fails before asking anything, and makes nothing.
    #[tokio::test]
    async fn a_folder_with_no_database_is_an_error() -> Result<(), anyhow::Error> {
        let client = Client::new()?;
        let server = MockServer::start().await;
        Mock::given(path("/api/v1/revision")).respond_with(revision_is(1)).expect(0).mount(&server).await;
        expect_no_sync(&server).await;

        open_and_update(&server, &client).await.expect_err("no database");
        assert_eq!(std::fs::read_dir(&client.dir)?.count(), 0);
        server.verify().await;
        Ok(())
    }
}
