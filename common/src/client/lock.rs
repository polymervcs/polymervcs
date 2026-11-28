use std::{collections::{HashMap, HashSet}, path::PathBuf};

use serde::{Deserialize, Serialize};

use crate::{auth::loginsession::LoginSession, client::{ServerErrorMessage, refresh::ensure_fresh_session}, db::{branch::{Branch, BranchId}, commit::CommitId, filepath::FilePath, lock::{Lock, LockId, LockType}, lockrule::{LockRuleDestination, LockRuleDetails}, lockrulematcher::LockRuleMatcher, onetomany::branchparents::Parent}, get_workspace, localconfig::localconfig::LocalConfig, open_db, open_workspace_db, workspace::{manytomany::pendingfile::{PendingFile, PendingFileType}, op::{downloaddb::download_db, shouldupdatedb::open_and_update_db, undo::undo}, workspace::Workspace}, REQUEST_TIMEOUT};

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct FileLock {
    pub destination: LockRuleDestination,
    pub lock: Option<Lock>,
}

impl FileLock {
    pub fn is_locked_by(&self, workspace: &Workspace) -> bool {
        self.lock.as_ref().is_some_and(|lock| lock.lock_type == LockType::Locked && lock.user_id == workspace.user_id)
    }
}

pub async fn find_file_locks(db: &mut dyn toasty::Executor, working_parent: &Parent, paths: impl IntoIterator<Item = String>) -> Result<HashMap<String, FileLock>, anyhow::Error> {
    let lock_rules = LockRuleDetails::get_all(db).await?;
    if lock_rules.is_empty() { return Ok(HashMap::new()); }

    let Some(branch) = Branch::get_from_parent(db, working_parent).await? else {
        return Err(anyhow::anyhow!("The workspace's branch no longer exists"));
    };
    let full_branch_name = branch.branch_id.get_full_branch_name(db).await?;
    let matcher = LockRuleMatcher::new(lock_rules);
    let rules = matcher.for_branch(&full_branch_name);
    if rules.is_empty() { return Ok(HashMap::new()); }

    let mut locks: HashMap<(String, BranchId), Lock> = Lock::all().exec(db).await?
        .into_iter()
        .map(|lock| ((lock.file_path.clone(), lock.destination_branch_id), lock))
        .collect();

    let mut file_locks = HashMap::new();
    for path in paths {
        let Some(destination) = rules.destination(&path) else { continue; };
        let lock = locks.remove(&(path.clone(), destination.branch_id));
        file_locks.insert(path, FileLock { destination: destination.clone(), lock });
    }

    Ok(file_locks)
}

pub async fn lock_files(workspace_dir: &PathBuf, paths: Vec<String>) -> Result<Vec<LockId>, anyhow::Error> {
    let workspace = get_workspace(&mut open_workspace_db(workspace_dir).await?).await?;
    let login_session = ensure_fresh_session(&mut LocalConfig::read(&LocalConfig::path())?, &workspace.server_url).await?;

    let lock_ids = post_lock(&login_session, &workspace, paths).await?;
    download_db(&workspace.server_url, &login_session.access_token, workspace_dir).await?;

    Ok(lock_ids)
}

pub async fn release_locks(workspace_dir: &PathBuf, lock_ids: Vec<LockId>, remove: bool) -> Result<(), anyhow::Error> {
    #[derive(Serialize)]
    struct ReleaseLocksArgs {
        lock_ids: Vec<LockId>,
    }

    if lock_ids.is_empty() { return Ok(()); }

    let workspace = get_workspace(&mut open_workspace_db(workspace_dir).await?).await?;
    let login_session = ensure_fresh_session(&mut LocalConfig::read(&LocalConfig::path())?, &workspace.server_url).await?;

    reqwest::Client::new()
        .post(workspace.server_url.extend(&["api", "v1", "locks", if remove { "remove" } else { "release" }])?.extended_server_url)
        .timeout(REQUEST_TIMEOUT)
        .bearer_auth(&login_session.access_token)
        .json(&ReleaseLocksArgs { lock_ids })
        .send().await?
        .error_for_status_with_message().await?;

    download_db(&workspace.server_url, &login_session.access_token, workspace_dir).await?;

    Ok(())
}

pub async fn find_locks_for_paths(workspace_dir: &PathBuf, paths: Vec<String>) -> Result<Vec<Lock>, anyhow::Error> {
    let workspace = get_workspace(&mut open_workspace_db(workspace_dir).await?).await?;
    let login_session = ensure_fresh_session(&mut LocalConfig::read(&LocalConfig::path())?, &workspace.server_url).await?;
    let mut db = open_and_update_db(&workspace.server_url, &login_session.access_token, workspace_dir).await?;

    let mut file_locks = find_file_locks(&mut db, &workspace.working_parent, paths.clone()).await?;
    let mut locks = vec![];
    for path in paths {
        match file_locks.remove(&path) {
            Some(FileLock { lock: Some(lock), .. }) => locks.push(lock),
            Some(FileLock { destination, lock: None }) => return Err(anyhow::anyhow!("{path} has no lock toward {}", destination.full_branch_name)),
            None => return Err(anyhow::anyhow!("No lock rule covers {path} on this branch")),
        }
    }

    Ok(locks)
}

pub async fn auto_lock(workspace_dir: &PathBuf, paths: Vec<String>) -> Result<Vec<(String, String)>, anyhow::Error> {
    let mut workspace_db = open_workspace_db(workspace_dir).await?;
    let workspace = get_workspace(&mut workspace_db).await?;

    let mut pending_paths = vec![];
    for path in paths {
        if PendingFile::filter_by_path(&path).first().exec(&mut workspace_db).await?.is_some_and(|pending_file| !pending_file.is_dir) {
            pending_paths.push(path);
        }
    }
    if pending_paths.is_empty() { return Ok(vec![]); }

    let needs_lock = |file_locks: HashMap<String, FileLock>| file_locks.into_iter()
        .filter(|(_, file_lock)| !file_lock.is_locked_by(&workspace))
        .map(|(path, _)| path)
        .collect::<Vec<_>>();

    let mut db = open_db(workspace_dir).await?;
    let paths = needs_lock(find_file_locks(&mut db, &workspace.working_parent, pending_paths).await?);
    if paths.is_empty() { return Ok(vec![]); }

    let login_session = ensure_fresh_session(&mut LocalConfig::read(&LocalConfig::path())?, &workspace.server_url).await?;
    let mut db = open_and_update_db(&workspace.server_url, &login_session.access_token, workspace_dir).await?;
    let paths = needs_lock(find_file_locks(&mut db, &workspace.working_parent, paths).await?);
    if paths.is_empty() { return Ok(vec![]); }

    let mut failed = vec![];
    for path in paths {
        if let Err(err) = post_lock(&login_session, &workspace, vec![path.clone()]).await {
            failed.push((path, err.to_string()));
        }
    }
    download_db(&workspace.server_url, &login_session.access_token, workspace_dir).await?;

    Ok(failed)
}

pub async fn undo_releasing_locks(workspace_dir: PathBuf) -> Result<(), anyhow::Error> {
    let before = changed_paths(&workspace_dir).await?;
    undo(workspace_dir.clone()).await?;
    let after = changed_paths(&workspace_dir).await?;
    let undone = before.difference(&after).cloned().collect::<HashSet<_>>();
    if undone.is_empty() { return Ok(()); }

    let workspace = get_workspace(&mut open_workspace_db(&workspace_dir).await?).await?;
    let mut db = open_db(&workspace_dir).await?;
    let lock_ids = Lock::filter(Lock::fields().user_id().eq(workspace.user_id)).exec(&mut db).await?
        .into_iter()
        .filter(|lock| lock.lock_type == LockType::Locked && lock.workspace_name == workspace.name && undone.contains(&lock.file_path))
        .map(|lock| lock.lock_id)
        .collect::<Vec<_>>();

    release_locks(&workspace_dir, lock_ids, false).await
        .map_err(|err| anyhow::anyhow!("The changes were undone, but their file locks couldn't be released: {err}"))
}

async fn changed_paths(workspace_dir: &PathBuf) -> Result<HashSet<String>, anyhow::Error> {
    let mut workspace_db = open_workspace_db(workspace_dir).await?;
    let workspace = get_workspace(&mut workspace_db).await?;
    let mut db = open_db(workspace_dir).await?;

    let mut paths = HashSet::new();
    for pending_file in workspace.pending_files().exec(&mut workspace_db).await? {
        let PendingFile { path, pending_file_type, .. } = pending_file;
        match pending_file_type {
            PendingFileType::Renamed { renamed_file_id: file_id } | PendingFileType::RenamedAndChanged { renamed_and_changed_file_id: file_id } => {
                paths.insert(FilePath::get_or_err(&mut db, &file_id).await?.path);
            },
            PendingFileType::Add | PendingFileType::Changed { .. } | PendingFileType::Delete { .. } => {},
        }
        paths.insert(path);
    }

    Ok(paths)
}

async fn post_lock(login_session: &LoginSession, workspace: &Workspace, paths: Vec<String>) -> Result<Vec<LockId>, anyhow::Error> {
    #[derive(Serialize)]
    struct LockArgs {
        paths: Vec<String>,
        working_parent: Parent,
        merge_from: Option<CommitId>,
        workspace_name: String,
    }

    Ok(reqwest::Client::new()
        .post(workspace.server_url.extend(&["api", "v1", "locks"])?.extended_server_url)
        .timeout(REQUEST_TIMEOUT)
        .bearer_auth(&login_session.access_token)
        .json(&LockArgs {
            paths,
            working_parent: workspace.working_parent.clone(),
            merge_from: (*workspace.active_merge).as_ref().map(|active_merge| *active_merge.from_commit_id()),
            workspace_name: workspace.name.clone(),
        })
        .send().await?
        .error_for_status_with_message().await?
        .json().await?)
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct LockDisplayData {
    pub lock: Lock,
    pub destination_full_branch_name: String,
    pub holder_full_branch_name: String,
}

pub async fn find_locks(workspace_dir: &PathBuf) -> Result<Vec<LockDisplayData>, anyhow::Error> {
    let workspace = get_workspace(&mut open_workspace_db(workspace_dir).await?).await?;
    let login_session = ensure_fresh_session(&mut LocalConfig::read(&LocalConfig::path())?, &workspace.server_url).await?;
    let mut db = open_and_update_db(&workspace.server_url, &login_session.access_token, workspace_dir).await?;

    let mut branch_names = HashMap::new();
    let mut locks = vec![];
    for lock in Lock::all().exec(&mut db).await? {
        let mut full_name = async |branch_id: BranchId| -> Result<String, anyhow::Error> {
            if let Some(name) = branch_names.get(&branch_id) { return Ok(String::clone(name)); }
            let name = branch_id.get_full_branch_name(&mut db).await?;
            branch_names.insert(branch_id, name.clone());
            Ok(name)
        };
        let destination_full_branch_name = full_name(lock.destination_branch_id).await?;
        let holder_full_branch_name = full_name(lock.holder_branch_id).await?;
        locks.push(LockDisplayData { lock, destination_full_branch_name, holder_full_branch_name });
    }
    locks.sort_by(|a, b| a.lock.file_path.cmp(&b.lock.file_path).then_with(|| a.destination_full_branch_name.cmp(&b.destination_full_branch_name)));

    Ok(locks)
}
