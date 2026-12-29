//! The client's lock requests, against a mock server: `lock_files`, `release_locks`, `auto_lock`,
//! `find_locks_for_paths`, `undo_releasing_locks` and `find_locks`.
//!
//! `lock_files` and `release_locks` send their request, then sync to get what the server wrote. `find_locks_for_paths`
//! and `find_locks` ask the server for its revision and sync when it's ahead. `auto_lock` first checks the workspace's
//! own copy of the repository, asking nothing when no pending file needs a lock, then asks the revision (syncing when
//! the server is ahead), checks again, sends one request per path, and syncs. `undo_releasing_locks` undoes, then
//! releases the workspace's locks on what was undone, from its own copy.
//!
//! The mock answers as the server does: it keeps the server's locks and revision, locks and releases them as
//! `server/src/db/op/lock.rs` does (with its refusals of a path no rule covers, a lock held by someone else and a lock
//! that's gone, but not its check that a file is changed from its latest version), and answers a sync with every lock
//! changed or deleted since the revision asked from, and every lock rule. So the workspace's repository ends up with
//! the change, and the tests read it back from there.
//!
//! Every test checks the requests sent, in order (`requests`), and that each carried the session's access token.
//!
//! Each test installs a `TestHome` and saves a session for the mock server.

use std::{
    collections::HashMap,
    sync::{Arc, Mutex, MutexGuard},
};

use common::{
    auth::{loginsession::LoginSession, validation::serverurl::ServerUrl},
    client::{
        lock::{auto_lock, find_locks, find_locks_for_paths, lock_files, release_locks, undo_releasing_locks},
        sessionstore::save_session,
    },
    clientargs::SyncResponse,
    db::{
        branch::{Branch, BranchId},
        commit::CommitId,
        lock::{Lock, LockId, LockType},
        lockrule::{LockRule, LockRuleDetails},
        lockrulematcher::LockRuleMatcher,
        manytomany::lockruledestinations::LockRuleDestinations,
        onetomany::{branchcommits::BranchCommits, branchparents::Parent},
        repository::{Repository, RepositoryId},
        user::UserId,
        workspaceid::WorkspaceId,
    },
    paths::RepoPath,
    testing::{TEST_WORKSPACE_ID, TestHome, TestWorkspace, Tree, rp, sync::sync_frame},
    workspace::op::{
        pending::{refresh_pending, update_pending_file_to_be_committed},
        renamefile::rename_file,
    },
};
use jiff::Timestamp;
use rstest::rstest;
use serde_json::{Value, json};
use uuid::Uuid;
use wiremock::{Mock, MockServer, Request, Respond, ResponseTemplate, matchers::any};

/// The access token of the session saved for the mock server, which every request must carry.
const TOKEN: &str = "access";

/// Someone else, and the workspace they lock from.
const OTHER_USER: UserId = UserId(Uuid::from_u128(99));
const THEIRS: WorkspaceId = WorkspaceId(Uuid::from_u128(98));
/// Another workspace of the user's.
const LAPTOP: WorkspaceId = WorkspaceId(Uuid::from_u128(97));

/// The server's refusals, as `server/src/db/op/lock.rs` gives them.
const GONE: &str = "One of the locks no longer exists";
const CHANGED_HANDS: &str = "The lock on a.png has changed hands. Try again";

/// A session far from expiry, so it's used as it is.
fn session() -> LoginSession {
    LoginSession {
        access_token: TOKEN.to_owned(),
        token_type: "bearer".to_owned(),
        expires_at: "2100-01-01T00:00:00Z".parse().unwrap(),
        refresh_token: "refresh".to_owned(),
        ..LoginSession::default()
    }
}

/// Four files a lock rule covers, and one it doesn't.
fn tree() -> Tree {
    Tree::new()
        .file("a.png", "a")
        .file("b.png", "b")
        .file("c.png", "c")
        .file("d.png", "d")
        .file("notes.txt", "notes")
}

/// An error the server sends, with its message as the server's `ErrorPayload` has it.
fn refused(status: u16, message: &str) -> ResponseTemplate {
    ResponseTemplate::new(status).set_body_json(json!({ "message": message, "code": status }))
}

/// A sync that sends nothing, at `repository`'s revision.
fn no_changes(repository: Repository) -> SyncResponse {
    SyncResponse {
        repository,
        full_resync: false,
        branches: vec![],
        commits: vec![],
        branch_commits: vec![],
        branch_parents: vec![],
        committed_files: vec![],
        ancestries: vec![],
        commit_changes: vec![],
        locks: vec![],
        lock_rules: vec![],
        lock_rule_destinations: vec![],
        deleted_branches: vec![],
        deleted_commits: vec![],
        deleted_locks: vec![],
    }
}

/// What the mock server holds.
struct State {
    repository: Repository,
    locks: HashMap<LockId, Lock>,
    /// Each deleted lock, with the revision that deleted it.
    deleted_locks: Vec<(LockId, u64)>,
    /// The lock rules, sent whole with every sync, as the server sends them.
    lock_rules: Vec<LockRule>,
    lock_rule_destinations: Vec<LockRuleDestinations>,
    matcher: LockRuleMatcher,
    /// Every branch's full name, and the branch of every commit, as the workspace had them when the server started.
    branch_names: HashMap<BranchId, String>,
    commit_branches: HashMap<CommitId, BranchId>,
    /// Who the server takes the requests to be from: the signed in user.
    user_id: UserId,
    /// What the server answers a lock or release request with, instead of making the change.
    refusal: Option<ResponseTemplate>,
    /// What the server answers a sync with, instead of the changes.
    sync_failure: Option<ResponseTemplate>,
}

impl State {
    /// Bumps the revision for a change, giving the new one.
    fn bump(&mut self) -> u64 {
        self.repository.revision += 1;
        self.repository.revision
    }

    /// Locks `path` toward `destination` for `user_id`'s workspace `workspace_id`, as another request to the server
    /// would, for a test to put the server ahead.
    fn lock(&mut self, path: &str, destination: BranchId, user_id: UserId, workspace_id: WorkspaceId) -> LockId {
        let revision = self.bump();
        let creation_time = Timestamp::now();
        let lock_id = LockId::new(&creation_time);
        self.locks.insert(lock_id, Lock {
            lock_id,
            file_path: rp(path),
            destination_branch_id: destination,
            holder_branch_id: destination,
            holder_commit_id: None,
            lock_type: LockType::Locked,
            user_id,
            workspace_id,
            creation_time,
            revision,
        });
        lock_id
    }

    /// Deletes a lock, as releasing or removing it does.
    fn delete_lock(&mut self, lock_id: LockId) {
        let revision = self.bump();
        self.locks.remove(&lock_id).expect("The lock is on the server");
        self.deleted_locks.push((lock_id, revision));
    }

    /// What a client at `since_revision` is sent.
    fn sync(&self, since_revision: u64) -> SyncResponse {
        let mut sync = no_changes(self.repository.clone());
        sync.locks = self.locks.values().filter(|lock| lock.revision > since_revision).cloned().collect();
        sync.deleted_locks = self.deleted_locks.iter().filter(|(_, revision)| *revision > since_revision).map(|(lock_id, _)| *lock_id).collect();
        sync.lock_rules = self.lock_rules.clone();
        sync.lock_rule_destinations = self.lock_rule_destinations.clone();
        sync
    }

    /// Answers `POST /api/v1/locks` as `lock_files` does.
    fn lock_request(&mut self, body: Value) -> ResponseTemplate {
        let sent = serde_json::from_value::<Vec<RepoPath>>(body["paths"].clone()).expect("Paths are sent");
        let working_parent = serde_json::from_value::<Parent>(body["working_parent"].clone()).expect("A parent is sent");
        let workspace_id = serde_json::from_value::<WorkspaceId>(body["workspace_id"].clone()).expect("A workspace ID is sent");
        let mut paths = vec![];
        for path in sent {
            if !paths.contains(&path) { paths.push(path); }
        }
        if paths.is_empty() {
            return refused(400, "Choose at least one file to lock");
        }

        let branch_id = match working_parent {
            Parent::Branch(branch_id) => branch_id,
            Parent::Commit(commit_id) => self.commit_branches[&commit_id],
        };
        let full_branch_name = &self.branch_names[&branch_id];
        let rules = self.matcher.for_branch(full_branch_name);
        let mut targets = vec![];
        for path in paths {
            let Some(destination) = rules.destination(&path) else {
                return refused(400, &format!("No lock rule covers {path} on {full_branch_name}"));
            };
            let lock = self.locks.values().find(|lock| lock.file_path == path && lock.destination_branch_id == destination.branch_id).cloned();
            if let Some(lock) = &lock && lock.lock_type == LockType::Locked && lock.user_id != self.user_id {
                return refused(409, &format!("{path} is locked by someone else"));
            }
            targets.push((path, destination.branch_id, lock));
        }

        let revision = self.bump();
        let now = Timestamp::now();
        let mut lock_ids = vec![];
        for (path, destination, lock) in targets {
            let lock = match lock {
                Some(lock) if lock.lock_type == LockType::Locked => Lock { holder_branch_id: branch_id, workspace_id, revision, ..lock },
                Some(lock) => Lock { lock_type: LockType::Locked, holder_branch_id: branch_id, user_id: self.user_id, workspace_id, creation_time: now, revision, ..lock },
                None => Lock {
                    lock_id: LockId::new(&now),
                    file_path: path,
                    destination_branch_id: destination,
                    holder_branch_id: branch_id,
                    holder_commit_id: None,
                    lock_type: LockType::Locked,
                    user_id: self.user_id,
                    workspace_id,
                    creation_time: now,
                    revision,
                },
            };
            lock_ids.push(lock.lock_id);
            self.locks.insert(lock.lock_id, lock);
        }
        ResponseTemplate::new(200).set_body_json(lock_ids)
    }

    /// Answers `POST /api/v1/locks/release` and `/remove` as `release_locks` does.
    fn release_request(&mut self, body: Value, remove: bool) -> ResponseTemplate {
        let lock_ids = serde_json::from_value::<Vec<LockId>>(body["lock_ids"].clone()).expect("Lock IDs are sent");
        if lock_ids.iter().any(|lock_id| !self.locks.contains_key(lock_id)) {
            return refused(404, GONE);
        }

        let revision = self.bump();
        for lock_id in lock_ids {
            let lock = self.locks[&lock_id].clone();
            match (remove, &lock.lock_type, lock.holder_commit_id) {
                (true, _, _) | (false, LockType::Locked, None) => {
                    self.locks.remove(&lock_id);
                    self.deleted_locks.push((lock_id, revision));
                },
                (false, LockType::Locked, Some(holder_commit_id)) => {
                    let holder_branch_id = self.commit_branches[&holder_commit_id];
                    self.locks.insert(lock_id, Lock { lock_type: LockType::Retained, holder_branch_id, revision, ..lock });
                },
                (false, LockType::Retained, _) => {},
            }
        }
        ResponseTemplate::new(200)
    }
}

struct Responder(Arc<Mutex<State>>);

impl Respond for Responder {
    fn respond(&self, request: &Request) -> ResponseTemplate {
        let bearer = request.headers.get("authorization").and_then(|value| value.to_str().ok());
        if bearer != Some(&format!("Bearer {TOKEN}")) {
            return ResponseTemplate::new(401);
        }

        let mut state = self.0.lock().unwrap();
        let body = || serde_json::from_slice::<Value>(&request.body).expect("The body is JSON");
        match (request.method.as_str(), request.url.path()) {
            ("GET", "/api/v1/revision") => ResponseTemplate::new(200).set_body_json(state.repository.revision),
            ("POST", "/api/v1/sync") => match &state.sync_failure {
                Some(failure) => failure.clone(),
                None => {
                    let since = body()["since_revision"].as_u64().expect("A revision is sent");
                    ResponseTemplate::new(200).set_body_bytes(sync_frame(state.sync(since)))
                },
            },
            ("POST", "/api/v1/locks" | "/api/v1/locks/release" | "/api/v1/locks/remove") if state.refusal.is_some() => state.refusal.clone().unwrap(),
            ("POST", "/api/v1/locks") => state.lock_request(body()),
            ("POST", "/api/v1/locks/release") => state.release_request(body(), false),
            ("POST", "/api/v1/locks/remove") => state.release_request(body(), true),
            _ => ResponseTemplate::new(404),
        }
    }
}

/// A mock server for `ws`'s repository, with the locks, lock rules and revision the workspace has.
struct LockServer {
    server: MockServer,
    state: Arc<Mutex<State>>,
}

impl LockServer {
    /// Starts the server, points `ws` at it, and saves a session for it.
    async fn start(ws: &mut TestWorkspace) -> Result<Self, anyhow::Error> {
        let server = Self::start_signed_out(ws).await?;
        save_session(&server.url(), &session()).await?;
        Ok(server)
    }

    /// `start`, without saving a session.
    async fn start_signed_out(ws: &mut TestWorkspace) -> Result<Self, anyhow::Error> {
        common::install_crypto_provider();
        let server = MockServer::start().await;
        ws.set_server_url(ServerUrl::try_new(server.address().to_string())?).await?;

        let db = &mut ws.repo.db;
        let mut branch_names = HashMap::new();
        for branch in Branch::all().exec(&mut *db).await? {
            branch_names.insert(branch.branch_id, branch.branch_id.get_full_branch_name(&mut *db).await?);
        }
        let state = Arc::new(Mutex::new(State {
            repository: Repository::get_by_repository_id(&mut *db, RepositoryId::ONLY).await?,
            locks: Lock::all().exec(&mut *db).await?.into_iter().map(|lock| (lock.lock_id, lock)).collect(),
            deleted_locks: vec![],
            lock_rules: LockRule::all().exec(&mut *db).await?,
            lock_rule_destinations: LockRuleDestinations::all().exec(&mut *db).await?,
            matcher: LockRuleMatcher::new(LockRuleDetails::get_all(&mut *db).await?),
            branch_names,
            commit_branches: BranchCommits::all().exec(&mut *db).await?.into_iter().map(|row| (row.commit_id, row.branch_id)).collect(),
            user_id: ws.repo.user_id,
            refusal: None,
            sync_failure: None,
        }));
        Mock::given(any()).respond_with(Responder(state.clone())).mount(&server).await;
        Ok(Self { server, state })
    }

    fn url(&self) -> ServerUrl {
        ServerUrl::try_new(self.server.address().to_string()).unwrap()
    }

    fn state(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap()
    }

    /// Has the server answer every lock and release request with `response`, making no change.
    fn refuse(&self, response: ResponseTemplate) {
        self.state().refusal = Some(response);
    }

    /// The server's revision.
    fn revision(&self) -> u64 {
        self.state().repository.revision
    }

    /// The requests the server got, in order, as `<METHOD> <path>`, with `from <revision>` after a sync. Checks each
    /// carried the access token.
    async fn requests(&self) -> Vec<String> {
        let requests = self.server.received_requests().await.expect("requests are recorded");
        for request in &requests {
            assert_eq!(request.headers.get("authorization").map(|value| value.to_str().unwrap()), Some(format!("Bearer {TOKEN}").as_str()), "{} {} has no access token", request.method, request.url.path());
        }
        requests.iter()
            .map(|request| match request.url.path() {
                "/api/v1/sync" => {
                    let body = serde_json::from_slice::<Value>(&request.body).unwrap();
                    format!("{} {} from {}", request.method, request.url.path(), body["since_revision"])
                },
                path => format!("{} {path}", request.method),
            })
            .collect()
    }

    /// The JSON body of each request to `path`, in order.
    async fn bodies(&self, path: &str) -> Vec<Value> {
        let requests = self.server.received_requests().await.expect("requests are recorded");
        requests.iter()
            .filter(|request| request.url.path() == path)
            .map(|request| serde_json::from_slice(&request.body).expect("The body is JSON"))
            .collect()
    }

    /// The JSON body of the only request to `path`.
    async fn body(&self, path: &str) -> Value {
        let mut bodies = self.bodies(path).await;
        assert_eq!(bodies.len(), 1, "{path} wasn't sent once");
        bodies.remove(0)
    }

    /// The paths of each lock request, sorted: `auto_lock` sends them in no particular order.
    async fn locked_paths(&self) -> Vec<Value> {
        let mut paths = self.bodies("/api/v1/locks").await.into_iter().map(|body| body["paths"].clone()).collect::<Vec<_>>();
        paths.sort_by_key(|paths| paths.to_string());
        paths
    }

    /// The error a request to `endpoint` with an error status and no message gives.
    fn status_error(&self, reason: &str, endpoint: &str) -> String {
        format!("HTTP status {reason} for url (http://{}/api/v1/{endpoint})", self.server.address())
    }

    fn not_signed_in(&self) -> String {
        format!("You are not signed in to {}", self.server.address())
    }
}

const REVISION: &str = "GET /api/v1/revision";
const POST_LOCKS: &str = "POST /api/v1/locks";
const RELEASE: &str = "POST /api/v1/locks/release";
const REMOVE: &str = "POST /api/v1/locks/remove";

/// The sync request after a change made from `revision`.
fn sync_from(revision: u64) -> String {
    format!("POST /api/v1/sync from {revision}")
}

/// A workspace on `main`'s only commit, holding `tree`, with a lock rule locking `*.png` toward `main`.
async fn workspace() -> Result<TestWorkspace, anyhow::Error> {
    let mut ws = TestWorkspace::with_tree(&tree()).await?;
    let main = ws.repo.main;
    ws.repo.lock_rule("*.png", &[main], &[]).await?;
    Ok(ws)
}

/// Locks `path` toward `main`, in the workspace's repository, for `user_id`'s workspace `workspace_id`.
async fn lock_as(ws: &mut TestWorkspace, path: &str, user_id: UserId, workspace_id: WorkspaceId) -> Result<LockId, anyhow::Error> {
    let (own_user, own_workspace) = (ws.repo.user_id, ws.repo.workspace_id);
    ws.repo.user_id = user_id;
    ws.repo.workspace_id = workspace_id;
    let main = ws.repo.main;
    let lock_id = ws.repo.lock(path, main, main).await;
    ws.repo.user_id = own_user;
    ws.repo.workspace_id = own_workspace;
    lock_id
}

/// Locks `path` toward `main` for this workspace.
async fn lock_mine(ws: &mut TestWorkspace, path: &str) -> Result<LockId, anyhow::Error> {
    let main = ws.repo.main;
    ws.repo.lock(path, main, main).await
}

/// What the tests call each workspace.
fn workspace_label(workspace_id: WorkspaceId) -> &'static str {
    match workspace_id {
        TEST_WORKSPACE_ID => "Workspace",
        LAPTOP => "Laptop",
        THEIRS => "Theirs",
        _ => "an unknown workspace",
    }
}

/// Each lock in the workspace's repository, sorted, as `<path>: <type> toward <branch> on <branch>, by <who> in
/// <workspace>`, where who is `me` (the workspace's user) or `them`.
async fn locks(ws: &mut TestWorkspace) -> Result<Vec<String>, anyhow::Error> {
    let mut lines = vec![];
    for lock in Lock::all().exec(&mut ws.repo.db).await? {
        let destination = lock.destination_branch_id.get_full_branch_name(&mut ws.repo.db).await?;
        let holder = lock.holder_branch_id.get_full_branch_name(&mut ws.repo.db).await?;
        let who = if lock.user_id == ws.repo.user_id { "me" } else { "them" };
        lines.push(format!("{}: {:?} toward {destination} on {holder}, by {who} in {}", lock.file_path, lock.lock_type, workspace_label(lock.workspace_id)));
    }
    lines.sort();
    Ok(lines)
}

/// The ID of the lock on `path` in the workspace's repository.
async fn lock_id(ws: &mut TestWorkspace, path: &str) -> Result<LockId, anyhow::Error> {
    let mut found = Lock::filter_by_file_path(rp(path)).exec(&mut ws.repo.db).await?;
    assert_eq!(found.len(), 1, "{path} doesn't have one lock");
    Ok(found.remove(0).lock_id)
}

/// The revision the workspace's repository was last synced to.
async fn synced_revision(ws: &mut TestWorkspace) -> Result<u64, anyhow::Error> {
    Ok(Repository::get_by_repository_id(&mut ws.repo.db, RepositoryId::ONLY).await?.revision)
}

/// Writes new contents to each file and records the changes.
async fn change(ws: &TestWorkspace, paths: &[&str]) -> Result<(), anyhow::Error> {
    for path in paths {
        ws.write(path, "changed")?;
    }
    refresh_pending(&ws.dir).await
}

fn paths(paths: &[&str]) -> Vec<RepoPath> {
    paths.iter().map(|path| rp(path)).collect()
}

/// A lock request's `paths`, as the client sends them.
fn sent_paths(paths: &[&str]) -> Value {
    json!(paths.iter().map(|path| rp(path)).collect::<Vec<_>>())
}

fn mine(path: &str) -> String {
    format!("{path}: Locked toward main on main, by me in Workspace")
}

fn theirs(path: &str) -> String {
    format!("{path}: Locked toward main on main, by them in Theirs")
}

mod lock_files {
    use super::*;

    /// Where the workspace works from.
    #[derive(Debug, Clone, Copy)]
    enum On {
        Commit,
        BranchWithNoCommits,
        OtherBranch,
    }

    /// The paths, the workspace's parent and name are sent, the server's lock IDs given back, and the locks synced.
    #[rstest]
    #[case::on_a_commit(On::Commit, "main")]
    #[case::on_a_branch_with_no_commits(On::BranchWithNoCommits, "main/feature")]
    #[case::on_another_branch(On::OtherBranch, "main/feature")]
    #[tokio::test]
    async fn locks_the_paths_and_syncs_them(#[case] on: On, #[case] holder: &str) -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let mut ws = workspace().await?;
        let main = ws.repo.main;
        let working_parent = match on {
            On::Commit => ws.workspace().await?.working_parent,
            On::BranchWithNoCommits => Parent::Branch(ws.repo.branch("feature", Parent::Branch(main)).await?),
            On::OtherBranch => {
                let feature = ws.repo.branch("feature", Parent::Branch(main)).await?;
                Parent::Commit(ws.repo.commit(feature, &tree()).await?)
            },
        };
        ws.reset_to(working_parent.clone()).await?;
        let server = LockServer::start(&mut ws).await?;
        let revision = server.revision();

        let lock_ids = lock_files(&ws.dir, paths(&["a.png", "b.png"])).await?;

        assert_eq!(server.requests().await, [POST_LOCKS, &sync_from(revision)]);
        let body = server.body("/api/v1/locks").await;
        assert_eq!(body["paths"], sent_paths(&["a.png", "b.png"]));
        assert_eq!(serde_json::from_value::<Parent>(body["working_parent"].clone())?, working_parent);
        assert_eq!(body["merge_from"], Value::Null);
        assert_eq!(body["workspace_id"], json!(TEST_WORKSPACE_ID));
        assert_eq!(lock_ids, [lock_id(&mut ws, "a.png").await?, lock_id(&mut ws, "b.png").await?]);
        let on = |path: &str| format!("{path}: Locked toward main on {holder}, by me in Workspace");
        assert_eq!(locks(&mut ws).await?, [on("a.png"), on("b.png")]);
        assert_eq!(synced_revision(&mut ws).await?, revision + 1);
        Ok(())
    }

    /// While merging, the commit being merged is sent too, as the server checks the file against it.
    #[tokio::test]
    async fn sends_the_commit_being_merged() -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let (mut ws, incoming) = TestWorkspace::merging(&tree(), &tree().file("a.png", "mine"), &tree().file("a.png", "theirs")).await?;
        let main = ws.repo.main;
        ws.repo.lock_rule("*.png", &[main], &[]).await?;
        let server = LockServer::start(&mut ws).await?;

        lock_files(&ws.dir, paths(&["a.png"])).await?;

        let body = server.body("/api/v1/locks").await;
        assert_eq!(serde_json::from_value::<Option<CommitId>>(body["merge_from"].clone())?, Some(incoming));
        assert_eq!(serde_json::from_value::<Parent>(body["working_parent"].clone())?, ws.workspace().await?.working_parent);
        assert_eq!(locks(&mut ws).await?, [mine("a.png")]);
        Ok(())
    }

    /// The locks of others the server has since the last sync come with the sync after.
    #[tokio::test]
    async fn the_sync_after_brings_other_changes_too() -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let mut ws = workspace().await?;
        let main = ws.repo.main;
        let theirs_before = lock_as(&mut ws, "d.png", OTHER_USER, THEIRS).await?;
        let server = LockServer::start(&mut ws).await?;
        let revision = server.revision();
        server.state().lock("c.png", main, OTHER_USER, THEIRS);
        server.state().delete_lock(theirs_before);

        lock_files(&ws.dir, paths(&["a.png"])).await?;

        assert_eq!(server.requests().await, [POST_LOCKS, &sync_from(revision)]);
        assert_eq!(locks(&mut ws).await?, [mine("a.png"), theirs("c.png")]);
        assert_eq!(synced_revision(&mut ws).await?, revision + 3);
        Ok(())
    }

    /// The server's reason for refusing is the error, and nothing is synced.
    #[rstest]
    #[case::locked_by_someone_else("b.png", None, "b.png is locked by someone else")]
    #[case::no_rule_covers_it("notes.txt", None, "No lock rule covers notes.txt on main")]
    #[case::not_allowed("a.png", Some(403), "You aren't allowed to lock files")]
    #[tokio::test]
    async fn a_refusal_gives_the_servers_reason(#[case] path: &str, #[case] status: Option<u16>, #[case] reason: &str) -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let mut ws = workspace().await?;
        lock_as(&mut ws, "b.png", OTHER_USER, THEIRS).await?;
        let server = LockServer::start(&mut ws).await?;
        let revision = server.revision();
        if let Some(status) = status {
            server.refuse(refused(status, reason));
        }

        let err = lock_files(&ws.dir, paths(&["a.png", path])).await.unwrap_err();

        assert_eq!(err.to_string(), reason);
        assert_eq!(server.requests().await, [POST_LOCKS]);
        assert_eq!(locks(&mut ws).await?, [theirs("b.png")]);
        assert_eq!(server.revision(), revision);
        assert_eq!(synced_revision(&mut ws).await?, revision);
        Ok(())
    }

    #[rstest]
    #[case::bad_request(400, "400 Bad Request")]
    #[case::internal_server_error(500, "500 Internal Server Error")]
    #[case::service_unavailable(503, "503 Service Unavailable")]
    #[tokio::test]
    async fn an_error_status_with_no_reason_names_the_status(#[case] status: u16, #[case] reason: &str) -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let mut ws = workspace().await?;
        let server = LockServer::start(&mut ws).await?;
        server.refuse(ResponseTemplate::new(status));

        let err = lock_files(&ws.dir, paths(&["a.png"])).await.unwrap_err();

        assert_eq!(err.to_string(), server.status_error(reason, "locks"));
        assert_eq!(server.requests().await, [POST_LOCKS]);
        assert!(locks(&mut ws).await?.is_empty());
        Ok(())
    }

    /// A success whose body isn't a list of lock IDs is an error, and nothing is synced.
    #[tokio::test]
    async fn an_answer_that_isnt_lock_ids_is_an_error() -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let mut ws = workspace().await?;
        let server = LockServer::start(&mut ws).await?;
        server.refuse(ResponseTemplate::new(200).set_body_string("locked"));

        let err = lock_files(&ws.dir, paths(&["a.png"])).await.unwrap_err();

        assert_eq!(err.to_string(), format!("error decoding response body for url (http://{}/api/v1/locks)", server.server.address()));
        assert_eq!(server.requests().await, [POST_LOCKS]);
        assert!(locks(&mut ws).await?.is_empty());
        Ok(())
    }

    /// Pinned: when the sync after it fails, the files have been locked but the call fails with the sync's error, and
    /// the workspace's repository doesn't have the locks until it next syncs.
    #[tokio::test]
    async fn a_failed_sync_after_is_an_error_though_the_files_were_locked() -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let mut ws = workspace().await?;
        let server = LockServer::start(&mut ws).await?;
        let revision = server.revision();
        server.state().sync_failure = Some(ResponseTemplate::new(500));

        let err = lock_files(&ws.dir, paths(&["a.png"])).await.unwrap_err();

        assert!(err.to_string().contains("500 Internal Server Error"), "{err:#}");
        assert_eq!(server.requests().await, [POST_LOCKS, &sync_from(revision)]);
        assert_eq!(server.state().locks.len(), 1);
        assert!(locks(&mut ws).await?.is_empty());

        // The next request syncs it
        server.state().sync_failure = None;
        find_locks(&ws.dir).await?;
        assert_eq!(locks(&mut ws).await?, [mine("a.png")]);
        Ok(())
    }
}

mod release_locks {
    use super::*;

    /// Releasing or removing a lock sends it to its endpoint, and the sync after takes it away; the others stay.
    #[rstest]
    #[case::release(false, RELEASE, "/api/v1/locks/release")]
    #[case::remove(true, REMOVE, "/api/v1/locks/remove")]
    #[tokio::test]
    async fn sends_the_locks_and_syncs(#[case] remove: bool, #[case] request: &str, #[case] path: &str) -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let mut ws = workspace().await?;
        let a = lock_mine(&mut ws, "a.png").await?;
        lock_mine(&mut ws, "b.png").await?;
        let c = lock_mine(&mut ws, "c.png").await?;
        let server = LockServer::start(&mut ws).await?;
        let revision = server.revision();

        release_locks(&ws.dir, vec![a, c], remove).await?;

        assert_eq!(server.requests().await, [request, &sync_from(revision)]);
        assert_eq!(server.body(path).await, json!({ "lock_ids": [a, c] }));
        assert_eq!(locks(&mut ws).await?, [mine("b.png")]);
        assert_eq!(synced_revision(&mut ws).await?, revision + 1);
        Ok(())
    }

    /// A lock kept by a commit on another branch is removed, but released stays as it is.
    #[rstest]
    #[case::release(false, 1)]
    #[case::remove(true, 0)]
    #[tokio::test]
    async fn a_retained_lock_is_only_removed(#[case] remove: bool, #[case] left: usize) -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let mut ws = workspace().await?;
        let main = ws.repo.main;
        let feature = ws.repo.branch("feature", Parent::Branch(main)).await?;
        let holder = ws.repo.commit(feature, &tree().file("a.png", "feature")).await?;
        let retained = ws.repo.retained_lock("a.png", main, holder).await?;
        let _server = LockServer::start(&mut ws).await?;

        release_locks(&ws.dir, vec![retained], remove).await?;

        assert_eq!(locks(&mut ws).await?.len(), left);
        Ok(())
    }

    /// With no locks to release, it's done without asking the server, or even being signed in.
    #[rstest]
    #[case::release(false)]
    #[case::remove(true)]
    #[tokio::test]
    async fn none_given_asks_nothing(#[case] remove: bool) -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let mut ws = workspace().await?;
        lock_mine(&mut ws, "a.png").await?;
        let server = LockServer::start_signed_out(&mut ws).await?;

        release_locks(&ws.dir, vec![], remove).await?;

        assert!(server.requests().await.is_empty());
        assert_eq!(locks(&mut ws).await?, [mine("a.png")]);
        Ok(())
    }

    /// A lock gone from the server since the last sync is refused with its reason, and nothing is synced.
    #[tokio::test]
    async fn a_lock_gone_from_the_server_is_refused() -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let mut ws = workspace().await?;
        let a = lock_mine(&mut ws, "a.png").await?;
        let b = lock_mine(&mut ws, "b.png").await?;
        let server = LockServer::start(&mut ws).await?;
        let revision = server.revision();
        server.state().delete_lock(b);

        let err = release_locks(&ws.dir, vec![a, b], false).await.unwrap_err();

        assert_eq!(err.to_string(), GONE);
        assert_eq!(server.requests().await, [RELEASE]);
        assert_eq!(locks(&mut ws).await?, [mine("a.png"), mine("b.png")]);
        assert_eq!(synced_revision(&mut ws).await?, revision);
        Ok(())
    }

    /// The server's reason for refusing is the error, and nothing is synced.
    #[rstest]
    #[case::changed_hands(false, 409, CHANGED_HANDS)]
    #[case::not_allowed(false, 403, "You aren't allowed to release this lock")]
    #[case::remove_not_allowed(true, 403, "You aren't allowed to remove this lock")]
    #[tokio::test]
    async fn a_refusal_gives_the_servers_reason(#[case] remove: bool, #[case] status: u16, #[case] reason: &str) -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let mut ws = workspace().await?;
        let a = lock_mine(&mut ws, "a.png").await?;
        let server = LockServer::start(&mut ws).await?;
        server.refuse(refused(status, reason));

        let err = release_locks(&ws.dir, vec![a], remove).await.unwrap_err();

        assert_eq!(err.to_string(), reason);
        assert_eq!(server.requests().await, [if remove { REMOVE } else { RELEASE }]);
        assert_eq!(locks(&mut ws).await?, [mine("a.png")]);
        Ok(())
    }

    #[rstest]
    #[case::release(false, "locks/release")]
    #[case::remove(true, "locks/remove")]
    #[tokio::test]
    async fn an_error_status_with_no_reason_names_the_status(#[case] remove: bool, #[case] endpoint: &str) -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let mut ws = workspace().await?;
        let a = lock_mine(&mut ws, "a.png").await?;
        let server = LockServer::start(&mut ws).await?;
        server.refuse(ResponseTemplate::new(500));

        let err = release_locks(&ws.dir, vec![a], remove).await.unwrap_err();

        assert_eq!(err.to_string(), server.status_error("500 Internal Server Error", endpoint));
        assert_eq!(locks(&mut ws).await?, [mine("a.png")]);
        Ok(())
    }
}

mod find_locks_for_paths {
    use super::*;

    /// Each path's lock, whoever holds it, in the order asked, asking the server only its revision when it isn't ahead. A
    /// path asked for twice used to give `No lock rule covers ...` the second time, as its lock had been taken out of
    /// the list the first time.
    #[tokio::test]
    async fn gives_each_paths_lock_in_the_order_asked() -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let mut ws = workspace().await?;
        let a = lock_mine(&mut ws, "a.png").await?;
        let b = lock_as(&mut ws, "b.png", OTHER_USER, THEIRS).await?;
        let server = LockServer::start(&mut ws).await?;

        let found = find_locks_for_paths(&ws.dir, paths(&["b.png", "a.png", "b.png"])).await?;

        assert_eq!(found.iter().map(|lock| lock.lock_id).collect::<Vec<_>>(), [b, a, b]);
        assert_eq!(server.requests().await, [REVISION]);
        Ok(())
    }

    /// When the server is ahead, it syncs first, so a lock taken since is found, and one released since isn't.
    #[tokio::test]
    async fn syncs_first_when_the_server_is_ahead() -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let mut ws = workspace().await?;
        let main = ws.repo.main;
        let a = lock_mine(&mut ws, "a.png").await?;
        let server = LockServer::start(&mut ws).await?;
        let revision = server.revision();
        let c = server.state().lock("c.png", main, OTHER_USER, THEIRS);
        server.state().delete_lock(a);

        let found = find_locks_for_paths(&ws.dir, paths(&["c.png"])).await?;
        assert_eq!(found.iter().map(|lock| lock.lock_id).collect::<Vec<_>>(), [c]);
        let err = find_locks_for_paths(&ws.dir, paths(&["a.png"])).await.unwrap_err();
        assert_eq!(err.to_string(), "a.png has no lock toward main");

        assert_eq!(server.requests().await, [REVISION, &sync_from(revision), REVISION]);
        assert_eq!(locks(&mut ws).await?, [theirs("c.png")]);
        Ok(())
    }

    /// A path with no lock, or that no lock rule covers, is an error, whatever else was asked.
    #[rstest]
    #[case::no_lock(&["a.png", "c.png"], "c.png has no lock toward main")]
    #[case::no_rule(&["notes.txt", "a.png"], "No lock rule covers notes.txt on this branch")]
    #[case::a_rule_excludes_it(&["a.png", "keep.png"], "No lock rule covers keep.png on this branch")]
    #[tokio::test]
    async fn a_path_without_a_lock_is_an_error(#[case] asked: &[&str], #[case] expected: &str) -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let mut ws = workspace().await?;
        let main = ws.repo.main;
        ws.repo.lock_rule("!keep.png", &[main], &[]).await?;
        lock_mine(&mut ws, "a.png").await?;
        let server = LockServer::start(&mut ws).await?;

        let err = find_locks_for_paths(&ws.dir, paths(asked)).await.unwrap_err();

        assert_eq!(err.to_string(), expected);
        assert_eq!(server.requests().await, [REVISION]);
        Ok(())
    }
}

mod find_locks {
    use super::*;

    /// Every lock, with its branches' full names, sorted by path, asking the server only its revision when it isn't
    /// ahead.
    #[tokio::test]
    async fn gives_every_lock_with_its_branch_names() -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let mut ws = workspace().await?;
        let main = ws.repo.main;
        let feature = ws.repo.branch("feature", Parent::Branch(main)).await?;
        let holder = ws.repo.commit(feature, &tree().file("c.png", "feature")).await?;
        ws.repo.retained_lock("c.png", main, holder).await?;
        lock_as(&mut ws, "b.png", OTHER_USER, THEIRS).await?;
        lock_mine(&mut ws, "a.png").await?;
        let server = LockServer::start(&mut ws).await?;

        let found = find_locks(&ws.dir).await?;

        let lines = found.iter()
            .map(|data| format!("{}: {:?} toward {} on {}", data.lock.file_path, data.lock.lock_type, data.destination_full_branch_name, data.holder_full_branch_name))
            .collect::<Vec<_>>();
        assert_eq!(lines, [
            "a.png: Locked toward main on main",
            "b.png: Locked toward main on main",
            "c.png: Retained toward main on main/feature",
        ]);
        assert_eq!(server.requests().await, [REVISION]);
        Ok(())
    }

    /// When the server is ahead, it syncs first.
    #[tokio::test]
    async fn syncs_first_when_the_server_is_ahead() -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let mut ws = workspace().await?;
        let main = ws.repo.main;
        let a = lock_mine(&mut ws, "a.png").await?;
        lock_mine(&mut ws, "b.png").await?;
        let server = LockServer::start(&mut ws).await?;
        let revision = server.revision();
        server.state().lock("c.png", main, OTHER_USER, THEIRS);
        server.state().delete_lock(a);

        let found = find_locks(&ws.dir).await?;

        assert_eq!(found.iter().map(|data| data.lock.file_path.to_string()).collect::<Vec<_>>(), ["b.png", "c.png"]);
        assert_eq!(server.requests().await, [REVISION, &sync_from(revision)]);
        assert_eq!(synced_revision(&mut ws).await?, revision + 2);
        Ok(())
    }

    /// With no locks, nothing.
    #[tokio::test]
    async fn none() -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let mut ws = workspace().await?;
        let server = LockServer::start(&mut ws).await?;

        assert!(find_locks(&ws.dir).await?.is_empty());
        assert_eq!(server.requests().await, [REVISION]);
        Ok(())
    }
}

mod auto_lock {
    use super::*;

    /// Each pending file a lock rule covers is locked with a request of its own, then the locks are synced. Files not
    /// pending, folders, and files no rule covers are left out.
    #[tokio::test]
    async fn locks_each_pending_file_a_rule_covers() -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let mut ws = workspace().await?;
        change(&ws, &["a.png", "b.png", "notes.txt"]).await?;
        ws.write("new.png", "new")?;
        ws.write("folder.png/x.txt", "x")?;
        refresh_pending(&ws.dir).await?;
        let server = LockServer::start(&mut ws).await?;
        let revision = server.revision();

        let failed = auto_lock(&ws.dir, paths(&["a.png", "b.png", "c.png", "notes.txt", "new.png", "folder.png"])).await?;

        assert!(failed.is_empty(), "{failed:?}");
        assert_eq!(server.requests().await, [REVISION, POST_LOCKS, POST_LOCKS, POST_LOCKS, &sync_from(revision)]);
        assert_eq!(server.locked_paths().await, [sent_paths(&["a.png"]), sent_paths(&["b.png"]), sent_paths(&["new.png"])]);
        assert_eq!(locks(&mut ws).await?, [mine("a.png"), mine("b.png"), mine("new.png")]);
        assert_eq!(synced_revision(&mut ws).await?, revision + 3);
        Ok(())
    }

    /// What needs no lock, by the workspace's own copy of the repository, is settled without asking the server, or
    /// being signed in.
    #[derive(Debug, Clone, Copy)]
    enum NoLockNeeded {
        NothingGiven,
        NotPending,
        AFolder,
        NoRuleCoversIt,
        LockedByMe,
        /// Pinned: a lock is the user's, whichever of their workspaces it's held in, so it isn't moved to this one.
        LockedByMeInAnotherWorkspace,
    }

    #[rstest]
    #[case::nothing_given(NoLockNeeded::NothingGiven)]
    #[case::not_pending(NoLockNeeded::NotPending)]
    #[case::a_folder(NoLockNeeded::AFolder)]
    #[case::no_rule_covers_it(NoLockNeeded::NoRuleCoversIt)]
    #[case::locked_by_me(NoLockNeeded::LockedByMe)]
    #[case::locked_by_me_in_another_workspace(NoLockNeeded::LockedByMeInAnotherWorkspace)]
    #[tokio::test]
    async fn what_needs_no_lock_asks_nothing(#[case] case: NoLockNeeded) -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let mut ws = workspace().await?;
        let user_id = ws.repo.user_id;
        let given = match case {
            NoLockNeeded::NothingGiven => {
                change(&ws, &["a.png"]).await?;
                vec![]
            },
            NoLockNeeded::NotPending => vec!["a.png"],
            NoLockNeeded::AFolder => {
                ws.write("folder.png/x.txt", "x")?;
                refresh_pending(&ws.dir).await?;
                vec!["folder.png"]
            },
            NoLockNeeded::NoRuleCoversIt => {
                change(&ws, &["notes.txt"]).await?;
                vec!["notes.txt"]
            },
            NoLockNeeded::LockedByMe => {
                change(&ws, &["a.png"]).await?;
                lock_mine(&mut ws, "a.png").await?;
                vec!["a.png"]
            },
            NoLockNeeded::LockedByMeInAnotherWorkspace => {
                change(&ws, &["a.png"]).await?;
                lock_as(&mut ws, "a.png", user_id, LAPTOP).await?;
                vec!["a.png"]
            },
        };
        let before = locks(&mut ws).await?;
        let server = LockServer::start_signed_out(&mut ws).await?;

        let failed = auto_lock(&ws.dir, paths(&given)).await?;

        assert!(failed.is_empty(), "{failed:?}");
        assert!(server.requests().await.is_empty(), "{:?}", server.requests().await);
        assert_eq!(locks(&mut ws).await?, before);
        Ok(())
    }

    /// A lock the user took on the server since the last sync (from another workspace, say) is found by syncing, so
    /// it isn't asked for.
    #[tokio::test]
    async fn a_lock_taken_since_is_found_by_syncing() -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let mut ws = workspace().await?;
        let main = ws.repo.main;
        let user_id = ws.repo.user_id;
        change(&ws, &["a.png"]).await?;
        let server = LockServer::start(&mut ws).await?;
        let revision = server.revision();
        server.state().lock("a.png", main, user_id, LAPTOP);

        let failed = auto_lock(&ws.dir, paths(&["a.png"])).await?;

        assert!(failed.is_empty(), "{failed:?}");
        assert_eq!(server.requests().await, [REVISION, &sync_from(revision)]);
        assert_eq!(locks(&mut ws).await?, ["a.png: Locked toward main on main, by me in Laptop"]);
        Ok(())
    }

    /// Pinned: a lock of the user's released on the server since the last sync isn't noticed, as the workspace's own
    /// copy is checked first, and the server isn't asked.
    #[tokio::test]
    async fn a_lock_released_since_isnt_noticed() -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let mut ws = workspace().await?;
        change(&ws, &["a.png"]).await?;
        let a = lock_mine(&mut ws, "a.png").await?;
        let server = LockServer::start(&mut ws).await?;
        server.state().delete_lock(a);

        let failed = auto_lock(&ws.dir, paths(&["a.png"])).await?;

        assert!(failed.is_empty(), "{failed:?}");
        assert!(server.requests().await.is_empty());
        assert!(server.state().locks.is_empty());
        Ok(())
    }

    /// Once another path has it sync, every pending path is checked again against what the server has: a lock of the
    /// user's released since is asked for again with the path that needed one. It used to check only the paths that
    /// needed a lock by the workspace's own copy, so neither that lock nor a path a lock rule added since covered was.
    #[tokio::test]
    async fn a_lock_released_since_is_noticed_once_another_path_syncs() -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let mut ws = workspace().await?;
        change(&ws, &["a.png", "b.png"]).await?;
        let a = lock_mine(&mut ws, "a.png").await?;
        let server = LockServer::start(&mut ws).await?;
        let revision = server.revision();
        server.state().delete_lock(a);

        let failed = auto_lock(&ws.dir, paths(&["a.png", "b.png"])).await?;

        assert!(failed.is_empty(), "{failed:?}");
        assert_eq!(server.requests().await, [REVISION, &sync_from(revision), POST_LOCKS, POST_LOCKS, &sync_from(revision + 1)]);
        assert_eq!(server.locked_paths().await, [sent_paths(&["a.png"]), sent_paths(&["b.png"])]);
        assert_eq!(locks(&mut ws).await?, [mine("a.png"), mine("b.png")]);
        Ok(())
    }

    /// A path the server refuses is given back with its reason; the others are still locked, and everything synced.
    #[tokio::test]
    async fn a_refused_path_is_given_back_and_the_others_locked() -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let mut ws = workspace().await?;
        change(&ws, &["a.png", "b.png", "c.png"]).await?;
        lock_as(&mut ws, "b.png", OTHER_USER, THEIRS).await?;
        let server = LockServer::start(&mut ws).await?;
        let revision = server.revision();

        let failed = auto_lock(&ws.dir, paths(&["a.png", "b.png", "c.png"])).await?;

        assert_eq!(failed, [(rp("b.png"), "b.png is locked by someone else".to_owned())]);
        assert_eq!(server.requests().await, [REVISION, POST_LOCKS, POST_LOCKS, POST_LOCKS, &sync_from(revision)]);
        assert_eq!(server.locked_paths().await, [sent_paths(&["a.png"]), sent_paths(&["b.png"]), sent_paths(&["c.png"])]);
        assert_eq!(locks(&mut ws).await?, [mine("a.png"), theirs("b.png"), mine("c.png")]);
        Ok(())
    }

    /// A lock someone else took since the last sync is found by syncing, then asked for, and refused.
    #[tokio::test]
    async fn a_lock_someone_else_took_since_is_refused() -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let mut ws = workspace().await?;
        let main = ws.repo.main;
        change(&ws, &["a.png"]).await?;
        let server = LockServer::start(&mut ws).await?;
        let revision = server.revision();
        server.state().lock("a.png", main, OTHER_USER, THEIRS);

        let failed = auto_lock(&ws.dir, paths(&["a.png"])).await?;

        assert_eq!(failed, [(rp("a.png"), "a.png is locked by someone else".to_owned())]);
        assert_eq!(server.requests().await, [REVISION, &sync_from(revision), POST_LOCKS, &sync_from(revision + 1)]);
        assert_eq!(locks(&mut ws).await?, [theirs("a.png")]);
        Ok(())
    }

    /// Every path is asked for even when each is refused, and each refusal given back, its error status named when
    /// the server gives no reason.
    #[rstest]
    #[case::with_a_reason(refused(403, "You aren't allowed to lock files"), None)]
    #[case::with_no_reason(ResponseTemplate::new(503), Some("503 Service Unavailable"))]
    #[tokio::test]
    async fn every_refusal_is_given_back(#[case] refusal: ResponseTemplate, #[case] status: Option<&str>) -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let mut ws = workspace().await?;
        change(&ws, &["a.png", "b.png"]).await?;
        let server = LockServer::start(&mut ws).await?;
        let revision = server.revision();
        server.refuse(refusal);
        let reason = match status {
            Some(status) => server.status_error(status, "locks"),
            None => "You aren't allowed to lock files".to_owned(),
        };

        let mut failed = auto_lock(&ws.dir, paths(&["a.png", "b.png"])).await?;

        failed.sort();
        assert_eq!(failed, [(rp("a.png"), reason.clone()), (rp("b.png"), reason)]);
        assert_eq!(server.requests().await, [REVISION, POST_LOCKS, POST_LOCKS, &sync_from(revision)]);
        assert!(locks(&mut ws).await?.is_empty());
        Ok(())
    }

    /// Pinned: when the sync after fails, the files have been locked but the call fails with the sync's error.
    #[tokio::test]
    async fn a_failed_sync_after_is_an_error_though_the_files_were_locked() -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let mut ws = workspace().await?;
        change(&ws, &["a.png"]).await?;
        let server = LockServer::start(&mut ws).await?;
        let revision = server.revision();
        server.state().sync_failure = Some(ResponseTemplate::new(500));

        let err = auto_lock(&ws.dir, paths(&["a.png"])).await.unwrap_err();

        assert!(err.to_string().contains("500 Internal Server Error"), "{err:#}");
        assert_eq!(server.requests().await, [REVISION, POST_LOCKS, &sync_from(revision)]);
        assert_eq!(server.state().locks.len(), 1);
        assert!(locks(&mut ws).await?.is_empty());
        Ok(())
    }
}

mod undo_releasing_locks {
    use super::*;

    /// After undoing, the locks this workspace holds on what was undone are released; others' locks, the user's locks
    /// from another workspace, and locks on what wasn't changed stay.
    #[tokio::test]
    async fn releases_the_workspaces_locks_on_what_was_undone() -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let mut ws = workspace().await?;
        let user_id = ws.repo.user_id;
        change(&ws, &["a.png", "b.png", "c.png", "notes.txt"]).await?;
        let a = lock_mine(&mut ws, "a.png").await?;
        lock_as(&mut ws, "b.png", user_id, LAPTOP).await?;
        lock_as(&mut ws, "c.png", OTHER_USER, THEIRS).await?;
        lock_mine(&mut ws, "d.png").await?;
        let server = LockServer::start(&mut ws).await?;
        let revision = server.revision();

        undo_releasing_locks(ws.dir.clone()).await?;

        assert_eq!(ws.disk_tree()?, tree());
        assert!(ws.pending().await?.is_empty(), "{:?}", ws.pending().await?);
        assert_eq!(server.requests().await, [RELEASE, &sync_from(revision)]);
        assert_eq!(server.body("/api/v1/locks/release").await, json!({ "lock_ids": [a] }));
        assert_eq!(locks(&mut ws).await?, [
            "b.png: Locked toward main on main, by me in Laptop".to_owned(),
            theirs("c.png"),
            mine("d.png"),
        ]);
        Ok(())
    }

    /// A renamed file's lock is released whether it's on the path it was renamed from or to.
    #[rstest]
    #[case::the_old_path("a.png")]
    #[case::the_new_path("z.png")]
    #[tokio::test]
    async fn a_renamed_files_lock_is_released(#[case] locked: &str) -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let mut ws = workspace().await?;
        ws.rename("a.png", "z.png")?;
        rename_file(&ws.dir, &rp("a.png"), rp("z.png")).await?;
        assert_eq!(ws.pending().await?, ["z.png: Renamed from a.png"]);
        let lock = lock_mine(&mut ws, locked).await?;
        let server = LockServer::start(&mut ws).await?;

        undo_releasing_locks(ws.dir.clone()).await?;

        assert_eq!(ws.disk_tree()?, tree());
        assert_eq!(server.body("/api/v1/locks/release").await, json!({ "lock_ids": [lock] }));
        assert!(locks(&mut ws).await?.is_empty());
        Ok(())
    }

    /// A change not to be committed isn't undone, so its lock stays.
    #[tokio::test]
    async fn what_isnt_undone_keeps_its_lock() -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let mut ws = workspace().await?;
        change(&ws, &["a.png", "b.png"]).await?;
        update_pending_file_to_be_committed(&ws.dir, false, rp("b.png")).await?;
        let a = lock_mine(&mut ws, "a.png").await?;
        lock_mine(&mut ws, "b.png").await?;
        let server = LockServer::start(&mut ws).await?;

        undo_releasing_locks(ws.dir.clone()).await?;

        assert_eq!(ws.pending().await?, ["b.png: Changed (not to be committed)"]);
        assert_eq!(server.body("/api/v1/locks/release").await, json!({ "lock_ids": [a] }));
        assert_eq!(locks(&mut ws).await?, [mine("b.png")]);
        Ok(())
    }

    /// With nothing to release (nothing undone, or no lock held by this workspace on what was), it's done without
    /// asking the server, or being signed in.
    #[rstest]
    #[case::nothing_pending(&[], "a.png", false)]
    #[case::no_lock_on_what_was_undone(&["b.png"], "a.png", false)]
    #[case::a_retained_lock(&["a.png"], "a.png", true)]
    #[tokio::test]
    async fn nothing_to_release_asks_nothing(#[case] changed: &[&str], #[case] locked: &str, #[case] retained: bool) -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let mut ws = workspace().await?;
        change(&ws, changed).await?;
        if retained {
            let main = ws.repo.main;
            let feature = ws.repo.branch("feature", Parent::Branch(main)).await?;
            let holder = ws.repo.commit(feature, &tree().file(locked, "feature")).await?;
            ws.repo.retained_lock(locked, main, holder).await?;
        } else {
            lock_mine(&mut ws, locked).await?;
        }
        let before = locks(&mut ws).await?;
        let server = LockServer::start_signed_out(&mut ws).await?;

        undo_releasing_locks(ws.dir.clone()).await?;

        assert_eq!(ws.disk_tree()?, tree());
        assert!(server.requests().await.is_empty());
        assert_eq!(locks(&mut ws).await?, before);
        Ok(())
    }

    /// When releasing fails (refused, or not signed in), the error says the changes were undone, and they were.
    #[rstest]
    #[case::refused(true)]
    #[case::not_signed_in(false)]
    #[tokio::test]
    async fn a_failed_release_says_the_changes_were_undone(#[case] signed_in: bool) -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let mut ws = workspace().await?;
        change(&ws, &["a.png"]).await?;
        lock_mine(&mut ws, "a.png").await?;
        let server = if signed_in { LockServer::start(&mut ws).await? } else { LockServer::start_signed_out(&mut ws).await? };
        server.refuse(refused(409, CHANGED_HANDS));

        let err = undo_releasing_locks(ws.dir.clone()).await.unwrap_err();

        let reason = if signed_in { CHANGED_HANDS.to_owned() } else { server.not_signed_in() };
        assert_eq!(err.to_string(), format!("The changes were undone, but their file locks couldn't be released: {reason}"));
        assert_eq!(ws.disk_tree()?, tree());
        assert!(ws.pending().await?.is_empty());
        assert_eq!(server.requests().await, if signed_in { vec![RELEASE.to_owned()] } else { vec![] });
        assert_eq!(locks(&mut ws).await?, [mine("a.png")]);
        Ok(())
    }
}

/// Not signed in to the workspace's server, each call that has something to ask fails before asking anything.
#[tokio::test]
async fn not_signed_in_is_an_error_and_sends_nothing() -> Result<(), anyhow::Error> {
    let _home = TestHome::install()?;
    let mut ws = workspace().await?;
    change(&ws, &["b.png"]).await?;
    let a = lock_mine(&mut ws, "a.png").await?;
    let server = LockServer::start_signed_out(&mut ws).await?;

    let errors = [
        lock_files(&ws.dir, paths(&["b.png"])).await.unwrap_err(),
        release_locks(&ws.dir, vec![a], false).await.unwrap_err(),
        release_locks(&ws.dir, vec![a], true).await.unwrap_err(),
        auto_lock(&ws.dir, paths(&["b.png"])).await.unwrap_err(),
        find_locks_for_paths(&ws.dir, paths(&["a.png"])).await.unwrap_err(),
        find_locks(&ws.dir).await.unwrap_err(),
    ];

    for err in errors {
        assert_eq!(err.to_string(), server.not_signed_in());
    }
    assert!(server.requests().await.is_empty());
    assert_eq!(locks(&mut ws).await?, [mine("a.png")]);
    Ok(())
}
