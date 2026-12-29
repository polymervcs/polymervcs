use std::collections::{HashMap, HashSet};

use common::{db::{branch::{Branch, BranchId}, commit::{Commit, CommitId}, diff::{find_changes, find_entries}, file::{FileEntry, FileId}, lock::{DeletedLock, Lock, LockId, LockType}, lockrule::{LockRuleDestination, LockRuleDetails}, lockrulematcher::LockRuleMatcher, onetomany::branchparents::Parent, user::UserId, workspaceid::WorkspaceId}, paths::{RepoPath, check_path}};
use dioxus::prelude::*;

use crate::{
    db::op::revision::bump_revision,
    events::{
        details::{lockacquired::LockAcquired, lockreleased::LockReleased, lockretained::LockRetained},
        event::Event,
        eventbranch::EventBranch,
        eventdetails::EventDetails,
        events::Events,
        lockreleasedcause::LockReleasedCause,
        lockretainedcause::LockRetainedCause,
    },
};

struct LockTarget {
    path: RepoPath,
    destination: LockRuleDestination,
    lock: Option<Lock>,
}

#[derive(Default)]
struct ChangedLocks {
    lock_ids: Vec<LockId>,
    holder_branch_ids: HashSet<BranchId>,
}

impl ChangedLocks {
    fn add(&mut self, lock_id: LockId, holder_branch_id: BranchId) {
        self.lock_ids.push(lock_id);
        self.holder_branch_ids.insert(holder_branch_id);
    }
}

pub async fn get_locks(db: &mut dyn toasty::Executor) -> Result<Vec<Lock>, anyhow::Error> {
    Ok(Lock::all().exec(db).await?)
}

pub async fn get_lock_owners(db: &mut dyn toasty::Executor, lock_ids: &[LockId]) -> Result<HashMap<LockId, UserId>, anyhow::Error> {
    let mut owners = HashMap::new();
    for lock_id in lock_ids {
        let Some(lock) = Lock::filter_by_lock_id(lock_id).first().exec(db).await? else {
            return Err(HttpError::new(StatusCode::NOT_FOUND, "One of the locks no longer exists").into());
        };
        owners.insert(*lock_id, lock.user_id);
    }

    Ok(owners)
}

pub async fn lock_files(db: &mut dyn toasty::Executor, events: &Events, user_id: UserId, workspace_id: WorkspaceId, working_parent: Parent, merge_from: Option<CommitId>, paths: Vec<RepoPath>) -> Result<Vec<LockId>, anyhow::Error> {
    let paths = paths.into_iter().collect::<HashSet<_>>();
    if paths.is_empty() {
        return Err(HttpError::new(StatusCode::BAD_REQUEST, "Choose at least one file to lock").into());
    }
    // Only a path a commit can have can be locked. A lock's path is stored with `/` between its names, so this also
    // keeps out a name holding one, which would be read back as two.
    for path in &paths {
        if path.is_root() || check_path(path).is_err() {
            return Err(HttpError::new(StatusCode::BAD_REQUEST, format!("{path:?} can't be locked, as no commit can have it")).into());
        }
    }

    let now = jiff::Timestamp::now();
    let mut lock_ids = vec![];
    let mut tx = db.transaction().await?;
    let event = {
        let revision = bump_revision(&mut tx).await?.revision;

        let Some(branch) = Branch::get_from_parent(&mut tx, &working_parent).await? else {
            return Err(HttpError::new(StatusCode::BAD_REQUEST, "The workspace's branch no longer exists").into());
        };
        let full_branch_name = branch.branch_id.get_full_branch_name(&mut tx).await?;
        let matcher = LockRuleMatcher::new(LockRuleDetails::get_all(&mut tx).await?);
        let rules = matcher.for_branch(&full_branch_name);

        let mut targets = vec![];
        for path in paths {
            let Some(destination) = rules.destination(&path) else {
                return Err(HttpError::new(StatusCode::BAD_REQUEST, format!("No lock rule covers {path} on {full_branch_name}")).into());
            };
            let lock = find_lock(&mut tx, &path, &destination.branch_id).await?;
            targets.push(LockTarget { path, destination: destination.clone(), lock });
        }

        let base_commit_ids = [working_parent.get_commit_id(&mut tx).await?, merge_from];
        check_can_lock(&mut tx, &user_id, &targets, &base_commit_ids, None).await?;

        let mut acquired = vec![];
        for LockTarget { path, destination, lock } in targets {
            match lock {
                Some(lock) if lock.lock_type == LockType::Locked => {
                    if lock.holder_branch_id != branch.branch_id || lock.workspace_id != workspace_id {
                        Lock::update_by_lock_id(&lock.lock_id)
                            .holder_branch_id(branch.branch_id)
                            .workspace_id(workspace_id)
                            .revision(revision)
                            .exec(&mut tx).await?;
                        acquired.push(lock.lock_id);
                    }
                    lock_ids.push(lock.lock_id);
                },
                Some(lock) => {
                    Lock::update_by_lock_id(&lock.lock_id)
                        .lock_type(LockType::Locked)
                        .holder_branch_id(branch.branch_id)
                        .user_id(user_id)
                        .workspace_id(workspace_id)
                        .creation_time(now)
                        .revision(revision)
                        .exec(&mut tx).await?;
                    acquired.push(lock.lock_id);
                    lock_ids.push(lock.lock_id);
                },
                None => {
                    let lock_id = LockId::new(&now);
                    toasty::create!(Lock {
                        lock_id,
                        file_path: path,
                        destination_branch_id: destination.branch_id,
                        holder_branch_id: branch.branch_id,
                        holder_commit_id: None,
                        lock_type: LockType::Locked,
                        user_id,
                        workspace_id,
                        creation_time: now,
                        revision,
                    }).exec(&mut tx).await?;
                    acquired.push(lock_id);
                    lock_ids.push(lock_id);
                },
            }
        }

        if acquired.is_empty() {
            None
        } else {
            Some(Event::new(Some(revision), Some(user_id), EventDetails::LockAcquired(LockAcquired {
                lock_ids: acquired,
                holder_branch: EventBranch::load(&mut tx, branch).await?,
                workspace_id,
            })))
        }
    };
    tx.commit().await?;
    if let Some(event) = event {
        events.publish(event);
    }

    Ok(lock_ids)
}

pub async fn release_locks(db: &mut dyn toasty::Executor, events: &Events, user_id: UserId, owners: HashMap<LockId, UserId>, remove: bool) -> Result<(), anyhow::Error> {
    let mut tx = db.transaction().await?;
    let new_events = {
        let revision = bump_revision(&mut tx).await?.revision;
        let mut released = ChangedLocks::default();
        let mut retained = ChangedLocks::default();
        let mut holder_commit_ids = HashSet::new();

        for (lock_id, owner) in owners {
            let Some(lock) = Lock::filter_by_lock_id(&lock_id).first().exec(&mut tx).await? else {
                return Err(HttpError::new(StatusCode::NOT_FOUND, "One of the locks no longer exists").into());
            };
            if lock.user_id != owner {
                return Err(HttpError::new(StatusCode::CONFLICT, format!("The lock on {} has changed hands. Try again", lock.file_path)).into());
            }

            match (remove, &lock.lock_type, lock.holder_commit_id) {
                (true, _, _) | (false, LockType::Locked, None) => {
                    delete_lock(&mut tx, lock_id, revision).await?;
                    released.add(lock_id, lock.holder_branch_id);
                },
                (false, LockType::Locked, Some(holder_commit_id)) => {
                    let Some(holder_branch) = CommitId::get_branch(&mut tx, &holder_commit_id).await? else {
                        return Err(anyhow::anyhow!("Commit {:?} has no branch", holder_commit_id));
                    };
                    Lock::update_by_lock_id(&lock_id)
                        .lock_type(LockType::Retained)
                        .holder_branch_id(holder_branch.branch_id)
                        .revision(revision)
                        .exec(&mut tx).await?;
                    retained.add(lock_id, holder_branch.branch_id);
                    holder_commit_ids.insert(holder_commit_id);
                },
                (false, LockType::Retained, _) => {},
            }
        }

        let mut new_events = vec![];
        if !retained.lock_ids.is_empty() {
            let mut holder_commit_ids = holder_commit_ids.into_iter();
            let holder_commit_id = match (holder_commit_ids.next(), holder_commit_ids.next()) {
                (Some(holder_commit_id), None) => Some(holder_commit_id),
                _ => None,
            };
            new_events.push(Event::new(Some(revision), Some(user_id), EventDetails::LockRetained(LockRetained {
                cause: LockRetainedCause::Released,
                lock_ids: retained.lock_ids,
                holder_branches: EventBranch::load_all(&mut tx, retained.holder_branch_ids).await?,
                holder_commit_id,
            })));
        }
        if !released.lock_ids.is_empty() {
            new_events.push(Event::new(Some(revision), Some(user_id), EventDetails::LockReleased(LockReleased {
                cause: if remove { LockReleasedCause::Removed } else { LockReleasedCause::Released },
                lock_ids: released.lock_ids,
                holder_branches: EventBranch::load_all(&mut tx, released.holder_branch_ids).await?,
            })));
        }
        new_events
    };
    tx.commit().await?;
    for event in new_events {
        events.publish(event);
    }

    Ok(())
}

/// Retains or releases the locks on the files `commit` changed, and gives the events to publish once it's committed.
pub(crate) async fn apply_commit_locks(tx: &mut toasty::Transaction<'_>, user_id: &UserId, workspace_id: WorkspaceId, branch: &Branch, commit: &Commit, parent_root_file_id: Option<FileId>, revision: u64) -> Result<Vec<Event>, anyhow::Error> {
    let lock_rules = LockRuleDetails::get_all(tx).await?;
    if lock_rules.is_empty() { return Ok(vec![]); }

    let full_branch_name = branch.branch_id.get_full_branch_name(tx).await?;
    let matcher = LockRuleMatcher::new(lock_rules);
    let rules = matcher.for_branch(&full_branch_name);
    if rules.is_empty() { return Ok(vec![]); }

    let changes = find_changes(tx, parent_root_file_id, Some(commit.root_file_id), &[]).await?;
    let changed_files = changes.changed.into_iter()
        .chain(changes.added)
        .chain(changes.deleted)
        .filter(|path| !changes.dir_paths.contains(path));

    let mut targets = vec![];
    for path in changed_files {
        let Some(destination) = rules.destination(&path) else { continue; };
        let lock = find_lock(tx, &path, &destination.branch_id).await?;
        targets.push(LockTarget { path, destination: destination.clone(), lock });
    }
    if targets.is_empty() { return Ok(vec![]); }

    check_can_lock(tx, user_id, &targets, &[commit.parent_commit_id, commit.merge_from_commit_id], Some(commit)).await?;

    let mut released = ChangedLocks::default();
    let mut retained = vec![];
    for LockTarget { path, destination, lock } in targets {
        match lock {
            Some(lock) if destination.branch_id == branch.branch_id => {
                delete_lock(tx, lock.lock_id, revision).await?;
                released.add(lock.lock_id, lock.holder_branch_id);
            },
            None if destination.branch_id == branch.branch_id => {},
            Some(lock) => {
                Lock::update_by_lock_id(&lock.lock_id)
                    .lock_type(LockType::Retained)
                    .holder_branch_id(branch.branch_id)
                    .holder_commit_id(Some(commit.commit_id))
                    .user_id(*user_id)
                    .workspace_id(workspace_id)
                    .revision(revision)
                    .exec(&mut *tx).await?;
                retained.push(lock.lock_id);
            },
            None => {
                let lock_id = LockId::new(&commit.creation_time);
                toasty::create!(Lock {
                    lock_id,
                    file_path: path,
                    destination_branch_id: destination.branch_id,
                    holder_branch_id: branch.branch_id,
                    holder_commit_id: Some(commit.commit_id),
                    lock_type: LockType::Retained,
                    user_id: *user_id,
                    workspace_id,
                    creation_time: commit.creation_time,
                    revision,
                }).exec(&mut *tx).await?;
                retained.push(lock_id);
            },
        }
    }

    let mut new_events = vec![];
    if !retained.is_empty() {
        new_events.push(Event::new(Some(revision), Some(*user_id), EventDetails::LockRetained(LockRetained {
            cause: LockRetainedCause::Committed,
            lock_ids: retained,
            holder_branches: EventBranch::load_all(tx, HashSet::from([branch.branch_id])).await?,
            holder_commit_id: Some(commit.commit_id),
        })));
    }
    if !released.lock_ids.is_empty() {
        new_events.push(Event::new(Some(revision), Some(*user_id), EventDetails::LockReleased(LockReleased {
            cause: LockReleasedCause::Committed,
            lock_ids: released.lock_ids,
            holder_branches: EventBranch::load_all(tx, released.holder_branch_ids).await?,
        })));
    }

    Ok(new_events)
}

async fn check_can_lock(tx: &mut toasty::Transaction<'_>, user_id: &UserId, targets: &[LockTarget], base_commit_ids: &[Option<CommitId>], new_commit: Option<&Commit>) -> Result<(), anyhow::Error> {
    for LockTarget { path, lock, .. } in targets {
        if let Some(lock) = lock && lock.lock_type == LockType::Locked && lock.user_id != *user_id {
            return Err(HttpError::new(StatusCode::CONFLICT, format!("{path} is locked by someone else")).into());
        }
    }

    let to_check = targets.iter()
        .filter(|target| !target.lock.as_ref().is_some_and(|lock| lock.lock_type == LockType::Locked))
        .collect::<Vec<_>>();
    if to_check.is_empty() { return Ok(()); }

    let paths = to_check.iter().map(|target| target.path.clone()).collect::<HashSet<_>>();
    let mut bases = vec![];
    for base_commit_id in base_commit_ids.iter().flatten() {
        bases.push(files_at(tx, Some(*base_commit_id), &paths).await?);
    }
    if bases.is_empty() {
        bases.push(HashMap::new());
    }

    let mut destination_latest = HashMap::<BranchId, Option<CommitId>>::new();
    let mut latest_by_commit = HashMap::<Option<CommitId>, HashSet<RepoPath>>::new();
    let mut latest_commit_ids = vec![];
    for target in &to_check {
        let latest_commit_id = match target.lock.as_ref().and_then(|lock| lock.holder_commit_id) {
            Some(holder_commit_id) => Some(holder_commit_id),
            None => match destination_latest.get(&target.destination.branch_id) {
                Some(latest) => *latest,
                None => {
                    // A branch without commits of its own has what it was branched from
                    let latest = match target.destination.branch_id.get_latest_commit(tx).await? {
                        Some(latest) if new_commit.is_some_and(|new_commit| new_commit.commit_id == latest.commit_id) => latest.parent_commit_id,
                        Some(latest) => Some(latest.commit_id),
                        None => target.destination.branch_id.get_parent_commit(tx).await?.map(|commit| commit.commit_id),
                    };
                    destination_latest.insert(target.destination.branch_id, latest);
                    latest
                },
            },
        };
        latest_by_commit.entry(latest_commit_id).or_default().insert(target.path.clone());
        latest_commit_ids.push(latest_commit_id);
    }

    let mut latest_files = HashMap::new();
    for (commit_id, paths) in &latest_by_commit {
        latest_files.insert(*commit_id, files_at(tx, *commit_id, paths).await?);
    }

    for (target, latest_commit_id) in to_check.into_iter().zip(latest_commit_ids) {
        #[expect(clippy::indexing_slicing, reason = "latest_files has every commit in latest_commit_ids, through latest_by_commit")]
        let latest = latest_files[&latest_commit_id].get(&target.path);
        if bases.iter().any(|base| base.get(&target.path) == latest) { continue; }

        let newer_on = match latest_commit_id {
            Some(commit_id) if target.lock.is_some() => match CommitId::get_branch(tx, &commit_id).await? {
                Some(branch) => branch.branch_id.get_full_branch_name(tx).await?,
                None => target.destination.full_branch_name.clone(),
            },
            _ => target.destination.full_branch_name.clone(),
        };
        return Err(HttpError::new(StatusCode::CONFLICT, format!("{} can only be changed from its latest version, which is on {newer_on}", target.path)).into());
    }

    Ok(())
}

async fn files_at(db: &mut dyn toasty::Executor, commit_id: Option<CommitId>, paths: &HashSet<RepoPath>) -> Result<HashMap<RepoPath, FileEntry>, anyhow::Error> {
    let Some(commit_id) = commit_id else { return Ok(HashMap::new()) };
    let Some(commit) = Commit::filter_by_commit_id(&commit_id).first().exec(db).await? else {
        return Err(anyhow::anyhow!("Commit {:?} does not exist", commit_id));
    };

    Ok(find_entries(db, Some(commit.root_file_id), paths).await?
        .into_iter()
        .filter(|(_, entry)| !entry.is_dir())
        .collect())
}

async fn find_lock(db: &mut dyn toasty::Executor, path: &RepoPath, destination_branch_id: &BranchId) -> Result<Option<Lock>, anyhow::Error> {
    Ok(Lock::filter(Lock::fields().file_path().eq(path).and(Lock::fields().destination_branch_id().eq(destination_branch_id)))
        .first()
        .exec(db).await?)
}

async fn delete_lock(tx: &mut toasty::Transaction<'_>, lock_id: LockId, revision: u64) -> Result<(), anyhow::Error> {
    Lock::filter_by_lock_id(&lock_id).delete().exec(&mut *tx).await?;
    toasty::create!(DeletedLock { lock_id, time: jiff::Timestamp::now(), revision }).exec(&mut *tx).await?;
    Ok(())
}
