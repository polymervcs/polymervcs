//! The client's requests that change a commit already made, against a mock server: `edit_commit_message` and
//! `delete_commit`.
//!
//! `edit_commit_message` sends the new message and syncs, asking no revision first. `delete_commit` asks the revision
//! first, syncing when the server is ahead, and refuses what the workspace's repository says can't be deleted
//! (`get_delete_blocker`), a commit being merged from, and the workspace's own commit while anything is pending or
//! merging, all before asking the server anything more. The workspace's own commit can go otherwise: the workspace is
//! moved back to what came before it first, and put back on it when the server refuses. Then it syncs, and brings what
//! the deleted commit's ignore rules ignored back in line.
//!
//! The mock answers as the server does: it keeps the server's branches, commits and revision, makes the change it's
//! asked for (without the server's refusals, which a test asks for with `refuse`), and answers a sync with every change
//! since the revision asked from. So the workspace's repository ends up with the change, and the tests read it back
//! from there.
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
        commit::{delete_commit, edit_commit_message},
        sessionstore::save_session,
    },
    clientargs::SyncResponse,
    db::{
        branch::{Branch, BranchId},
        commit::{Commit, CommitId},
        onetomany::{branchcommits::BranchCommits, branchparents::{BranchParents, Parent}},
        repository::{Repository, RepositoryId},
        user::UserId,
    },
    testing::{TestHome, TestWorkspace, Tree, sync::sync_frame},
    workspace::op::pending::refresh_pending,
};
use jiff::Timestamp;
use rstest::rstest;
use serde_json::{Value, json};
use wiremock::{Mock, MockServer, Request, Respond, ResponseTemplate, matchers::any};

/// The access token of the session saved for the mock server, which every request must carry.
const TOKEN: &str = "access";

/// What stops a commit being deleted, as `get_delete_blocker` gives it.
const NOT_LATEST: &str = "Only the latest commit on a branch can be deleted";
const CHILDREN: &str = "This commit has branches created from it and cannot be deleted";
const MERGED_FROM: &str = "This commit has been merged from and cannot be deleted";
const LOCKS: &str = "File locks are retained by this commit, so they must be removed before it can be deleted";

/// `delete_commit`'s own refusals.
const MERGING_FROM: &str = "This commit is being merged from and cannot be deleted";
const PENDING: &str = "The workspace is on this commit, so its pending changes must be committed or undone before it can be deleted";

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

fn first() -> Tree {
    Tree::new().file("a.txt", "a").file("b/c.txt", "c")
}

fn second() -> Tree {
    Tree::new().file("a.txt", "a2").file("d.txt", "d")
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
    branches: HashMap<BranchId, Branch>,
    commits: HashMap<CommitId, Commit>,
    /// The branch of each commit.
    commit_branches: HashMap<CommitId, BranchId>,
    /// The rows each change wrote, one sync response each, at the revision it bumped the repository to.
    changes: Vec<SyncResponse>,
    /// Who the server takes the requests to be from: the signed in user.
    user_id: UserId,
    /// What the server answers a commit request with, instead of making the change.
    refusal: Option<ResponseTemplate>,
    /// What the server answers a sync with, instead of the changes.
    sync_failure: Option<ResponseTemplate>,
}

impl State {
    /// A new change: bumps the revision, and gives the sync response its rows go in.
    fn change(&mut self) -> &mut SyncResponse {
        self.repository.revision += 1;
        self.changes.push(no_changes(self.repository.clone()));
        self.changes.last_mut().unwrap()
    }

    /// Makes a branch as `create_branch` does.
    fn create_branch(&mut self, name: &str, parent: Parent) -> BranchId {
        let creation_time = Timestamp::now();
        let branch_id = BranchId::new(&creation_time);
        let any_branch = self.branches.values().next().expect("The server has a branch").clone();
        let user_id = self.user_id;
        let change = self.change();
        let revision = change.repository.revision;
        let branch = Branch { branch_id, name: name.to_owned(), creation_time, user_id, revision, ..any_branch };
        change.branches.push(branch.clone());
        change.branch_parents.push(BranchParents { branch_id, creation_time, revision, parent, branch: Default::default() });
        self.branches.insert(branch_id, branch);
        branch_id
    }

    /// Commits after `parent`, on its branch, with the same files.
    fn commit_after(&mut self, parent: CommitId) -> CommitId {
        let parent_commit = self.commits[&parent].clone();
        let branch_id = self.commit_branches[&parent];
        let commit_id = CommitId::new(self.repository.commit_count);
        self.repository.commit_count += 1;
        let creation_time = Timestamp::now();
        let user_id = self.user_id;
        let change = self.change();
        let revision = change.repository.revision;
        let commit = Commit {
            commit_id,
            root_file_id: parent_commit.root_file_id,
            message: format!("Commit {commit_id}"),
            creation_time,
            user_id,
            parent_commit_id: Some(parent),
            merge_from_commit_id: None,
            revision,
            branch_commit: Default::default(),
        };
        change.commits.push(commit.clone());
        change.branch_commits.push(BranchCommits { branch_id, commit_id, creation_time, revision, branch: Default::default(), commit: Default::default() });
        self.commits.insert(commit_id, commit);
        self.commit_branches.insert(commit_id, branch_id);
        commit_id
    }

    /// Changes a commit's message as `edit_commit_message` does.
    fn edit_message(&mut self, commit_id: CommitId, message: &str) {
        let edited = self.commits[&commit_id].clone();
        let change = self.change();
        let commit = Commit { message: message.to_owned(), revision: change.repository.revision, ..edited };
        change.commits.push(commit.clone());
        self.commits.insert(commit_id, commit);
    }

    /// Deletes a commit as `delete_commit` does.
    fn delete_commit(&mut self, commit_id: CommitId) {
        self.change().deleted_commits.push(commit_id);
        self.commits.remove(&commit_id);
        self.commit_branches.remove(&commit_id);
    }

    /// What a client at `since_revision` is sent.
    fn sync(&self, since_revision: u64) -> SyncResponse {
        let mut sync = no_changes(self.repository.clone());
        for change in self.changes.iter().filter(|change| change.repository.revision > since_revision) {
            sync.branches.extend(change.branches.iter().cloned());
            sync.branch_parents.extend(change.branch_parents.iter().cloned());
            sync.commits.extend(change.commits.iter().cloned());
            sync.branch_commits.extend(change.branch_commits.iter().cloned());
            sync.deleted_commits.extend(change.deleted_commits.iter().copied());
        }
        sync
    }

    /// Answers a commit request: a refusal if there is one, otherwise the change, made as the server makes it, or
    /// refused as the server refuses a commit that isn't there.
    fn commit_request(&mut self, request: &Request) -> ResponseTemplate {
        if let Some(refusal) = &self.refusal {
            return refusal.clone();
        }
        let missing = |commit_id: CommitId| refused(500, &format!("Commit {commit_id:?} does not exist"));
        match (request.method.as_str(), request.url.path()) {
            ("PATCH", "/api/v1/commit/message") => {
                let body = serde_json::from_slice::<Value>(&request.body).expect("The body is JSON");
                let commit_id = serde_json::from_value(body["commit_id"].clone()).expect("A commit is sent");
                let message = body["message"].as_str().expect("A message is sent");
                if !self.commits.contains_key(&commit_id) {
                    return missing(commit_id);
                }
                self.edit_message(commit_id, message);
                ResponseTemplate::new(200)
            },
            ("DELETE", path) => {
                let id = path.strip_prefix("/api/v1/commit/").expect("A commit is deleted");
                let commit_id = CommitId(id.parse().expect("The commit is a number"));
                if !self.commits.contains_key(&commit_id) {
                    return missing(commit_id);
                }
                self.delete_commit(commit_id);
                ResponseTemplate::new(200)
            },
            _ => ResponseTemplate::new(404),
        }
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
        match (request.method.as_str(), request.url.path()) {
            ("GET", "/api/v1/revision") => ResponseTemplate::new(200).set_body_json(state.repository.revision),
            ("POST", "/api/v1/sync") => match &state.sync_failure {
                Some(failure) => failure.clone(),
                None => {
                    let body = serde_json::from_slice::<Value>(&request.body).expect("The body is JSON");
                    let since = body["since_revision"].as_u64().expect("A revision is sent");
                    ResponseTemplate::new(200).set_body_bytes(sync_frame(state.sync(since)))
                },
            },
            ("PATCH", "/api/v1/commit/message") => state.commit_request(request),
            ("DELETE", path) if path.starts_with("/api/v1/commit/") => state.commit_request(request),
            _ => ResponseTemplate::new(404),
        }
    }
}

/// A mock server for `ws`'s repository, with the branches, commits and revision the workspace has.
struct CommitServer {
    server: MockServer,
    state: Arc<Mutex<State>>,
}

impl CommitServer {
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

        let state = Arc::new(Mutex::new(State {
            repository: Repository::get_by_repository_id(&mut ws.repo.db, RepositoryId::default()).await?,
            branches: Branch::all().exec(&mut ws.repo.db).await?.into_iter().map(|branch| (branch.branch_id, branch)).collect(),
            commits: Commit::all().exec(&mut ws.repo.db).await?.into_iter().map(|commit| (commit.commit_id, commit)).collect(),
            commit_branches: BranchCommits::all().exec(&mut ws.repo.db).await?.into_iter().map(|row| (row.commit_id, row.branch_id)).collect(),
            changes: vec![],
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

    /// Has the server answer the next commit request with `response`, making no change.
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

    /// The JSON body of the only request to `path`.
    async fn body(&self, path: &str) -> Value {
        let requests = self.server.received_requests().await.expect("requests are recorded");
        let mut sent = requests.iter().filter(|request| request.url.path() == path);
        let request = sent.next().unwrap_or_else(|| panic!("Nothing was sent to {path}"));
        assert!(sent.next().is_none(), "{path} was sent more than once");
        serde_json::from_slice(&request.body).expect("The body is JSON")
    }

    /// The error a request to `endpoint` with an error status and no message gives.
    fn status_error(&self, reason: &str, endpoint: &str) -> String {
        format!("HTTP status {reason} for url (http://{}/api/v1/{endpoint})", self.server.address())
    }
}

/// Every commit in the workspace's repository, with its message, sorted.
async fn commits(ws: &mut TestWorkspace) -> Result<Vec<(CommitId, String)>, anyhow::Error> {
    let mut commits = Commit::all().exec(&mut ws.repo.db).await?.into_iter()
        .map(|commit| (commit.commit_id, commit.message))
        .collect::<Vec<_>>();
    commits.sort();
    Ok(commits)
}

/// The message of `commit_id` in the workspace's repository.
async fn message(ws: &mut TestWorkspace, commit_id: CommitId) -> Result<String, anyhow::Error> {
    Ok(Commit::filter_by_commit_id(commit_id).first().exec(&mut ws.repo.db).await?.expect("The commit is there").message)
}

/// The revision the workspace's repository was last synced to.
async fn synced_revision(ws: &mut TestWorkspace) -> Result<u64, anyhow::Error> {
    Ok(Repository::get_by_repository_id(&mut ws.repo.db, RepositoryId::default()).await?.revision)
}

/// The sync request after a change made from `revision`.
fn sync_from(revision: u64) -> String {
    format!("POST /api/v1/sync from {revision}")
}

const REVISION: &str = "GET /api/v1/revision";
const PATCH_MESSAGE: &str = "PATCH /api/v1/commit/message";

fn delete_request(commit_id: CommitId) -> String {
    format!("DELETE /api/v1/commit/{commit_id}")
}

/// Checks the workspace is on `working_parent` with `tree` on disk, nothing pending and no merge.
async fn assert_workspace(ws: &mut TestWorkspace, working_parent: &Parent, tree: &Tree) -> Result<(), anyhow::Error> {
    assert_eq!(&ws.workspace().await?.working_parent, working_parent);
    assert!(ws.pending().await?.is_empty(), "{:?}", ws.pending().await?);
    assert!(ws.active_merge().await?.is_none());
    assert_eq!(&ws.disk_tree()?, tree);
    ws.check_disk().await
}

/// A workspace on `main`'s second commit, after `first`, with a branch `feature` made from the first holding one commit
/// of its own, and a mock server for it. Gives the commits: `main`'s first and second, and `feature`'s.
async fn workspace_with_commits() -> Result<(TestWorkspace, [CommitId; 3], CommitServer), anyhow::Error> {
    let mut ws = TestWorkspace::with_tree(&first()).await?;
    let main = ws.repo.main;
    let main_first = ws.repo.latest_commit(main).await?.unwrap();
    let main_second = ws.repo.commit(main, &second()).await?;
    let feature = ws.repo.branch("feature", Parent::Commit(main_first)).await?;
    let feature_first = ws.repo.commit(feature, &Tree::new().file("f.txt", "f")).await?;
    ws.reset_to(Parent::Commit(main_second)).await?;
    let server = CommitServer::start(&mut ws).await?;
    Ok((ws, [main_first, main_second, feature_first], server))
}

mod edit_commit_message {
    use super::*;

    /// The message is sent as given, and the synced commit has it. Nothing else changes, and the workspace stays where
    /// it is.
    #[rstest]
    #[case::plain("Fixed the build")]
    #[case::empty("")]
    #[case::several_lines("Title\n\nBody with \"quotes\", a \\ and ünïcödé 🎉\r\n")]
    #[tokio::test]
    async fn sends_the_message_and_syncs_it(#[case] new_message: &str) -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let (mut ws, [main_first, main_second, feature_first], server) = workspace_with_commits().await?;
        let revision = server.revision();
        let before = commits(&mut ws).await?;

        edit_commit_message(&main_second, new_message, &ws.dir).await?;

        assert_eq!(server.requests().await, [PATCH_MESSAGE, &sync_from(revision)]);
        assert_eq!(server.body("/api/v1/commit/message").await, json!({ "commit_id": main_second.0, "message": new_message }));
        assert_eq!(message(&mut ws, main_second).await?, new_message);
        let others = |commits: Vec<(CommitId, String)>| commits.into_iter().filter(|(commit_id, _)| *commit_id != main_second).collect::<Vec<_>>();
        assert_eq!(others(commits(&mut ws).await?), others(before));
        assert_eq!(commits(&mut ws).await?.len(), [main_first, main_second, feature_first].len());
        assert_eq!(synced_revision(&mut ws).await?, revision + 1);
        assert_workspace(&mut ws, &Parent::Commit(main_second), &second()).await
    }

    /// Any commit can be edited, not only the workspace's or its branch's latest.
    #[rstest]
    #[case::an_older_commit(0)]
    #[case::another_branchs_commit(2)]
    #[tokio::test]
    async fn edits_a_commit_the_workspace_isnt_on(#[case] which: usize) -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let (mut ws, commit_ids, server) = workspace_with_commits().await?;
        let commit_id = commit_ids[which];

        edit_commit_message(&commit_id, "Edited", &ws.dir).await?;

        assert_eq!(server.body("/api/v1/commit/message").await["commit_id"], json!(commit_id.0));
        assert_eq!(message(&mut ws, commit_id).await?, "Edited");
        assert_workspace(&mut ws, &Parent::Commit(commit_ids[1]), &second()).await
    }

    /// No revision is asked first: the sync after it brings what the server had already, and the edit.
    #[tokio::test]
    async fn the_sync_after_brings_other_changes() -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let (mut ws, [_, main_second, _], server) = workspace_with_commits().await?;
        let revision = server.revision();
        let later = server.state().commit_after(main_second);

        edit_commit_message(&main_second, "Edited", &ws.dir).await?;

        assert_eq!(server.requests().await, [PATCH_MESSAGE, &sync_from(revision)]);
        assert_eq!(message(&mut ws, main_second).await?, "Edited");
        assert_eq!(ws.repo.latest_commit(ws.repo.main).await?, Some(later));
        assert_eq!(synced_revision(&mut ws).await?, revision + 2);
        Ok(())
    }

    /// The server's reason for refusing is the error, and nothing is synced.
    #[rstest]
    #[case::not_allowed(403, "Only the commit's creator can edit its message")]
    #[case::missing(500, "Commit CommitId(99) does not exist")]
    #[tokio::test]
    async fn a_refusal_gives_the_servers_reason(#[case] status: u16, #[case] reason: &str) -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let (mut ws, [_, main_second, _], server) = workspace_with_commits().await?;
        let revision = server.revision();
        let before = commits(&mut ws).await?;
        server.refuse(refused(status, reason));

        let err = edit_commit_message(&main_second, "Edited", &ws.dir).await.unwrap_err();

        assert_eq!(err.to_string(), reason);
        assert_eq!(server.requests().await, [PATCH_MESSAGE]);
        assert_eq!(commits(&mut ws).await?, before);
        assert_eq!(synced_revision(&mut ws).await?, revision);
        Ok(())
    }

    /// A commit the server doesn't have, as its own mock refuses one.
    #[tokio::test]
    async fn a_commit_the_server_doesnt_have_gives_its_reason() -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let (ws, _, server) = workspace_with_commits().await?;

        let err = edit_commit_message(&CommitId(99), "Edited", &ws.dir).await.unwrap_err();

        assert_eq!(err.to_string(), "Commit CommitId(99) does not exist");
        assert_eq!(server.requests().await, [PATCH_MESSAGE]);
        Ok(())
    }

    #[rstest]
    #[case::bad_request(400, "400 Bad Request")]
    #[case::internal_server_error(500, "500 Internal Server Error")]
    #[case::service_unavailable(503, "503 Service Unavailable")]
    #[tokio::test]
    async fn an_error_status_with_no_reason_names_the_status(#[case] status: u16, #[case] reason: &str) -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let (mut ws, [_, main_second, _], server) = workspace_with_commits().await?;
        let before = commits(&mut ws).await?;
        server.refuse(ResponseTemplate::new(status));

        let err = edit_commit_message(&main_second, "Edited", &ws.dir).await.unwrap_err();

        assert_eq!(err.to_string(), server.status_error(reason, "commit/message"));
        assert_eq!(server.requests().await, [PATCH_MESSAGE]);
        assert_eq!(commits(&mut ws).await?, before);
        Ok(())
    }

    /// Pinned: when the sync after it fails, the message has been changed but the call fails with the sync's error,
    /// and the workspace's repository doesn't have it until it next syncs.
    #[tokio::test]
    async fn a_failed_sync_after_is_an_error_though_the_message_was_changed() -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let (mut ws, [main_first, main_second, _], server) = workspace_with_commits().await?;
        let revision = server.revision();
        let old_message = message(&mut ws, main_second).await?;
        server.state().sync_failure = Some(ResponseTemplate::new(500));

        let err = edit_commit_message(&main_second, "Edited", &ws.dir).await.unwrap_err();

        assert!(err.to_string().contains("500 Internal Server Error"), "{err:#}");
        assert_eq!(server.requests().await, [PATCH_MESSAGE, &sync_from(revision)]);
        assert_eq!(server.state().commits[&main_second].message, "Edited");
        assert_eq!(message(&mut ws, main_second).await?, old_message);
        assert_eq!(synced_revision(&mut ws).await?, revision);

        // The next request syncs it
        server.state().sync_failure = None;
        edit_commit_message(&main_first, "Also edited", &ws.dir).await?;
        assert_eq!(message(&mut ws, main_second).await?, "Edited");
        assert_eq!(message(&mut ws, main_first).await?, "Also edited");
        Ok(())
    }
}

mod delete_commit {
    use super::*;

    /// A commit the workspace isn't on is deleted from the workspace's repository, and the workspace stays where it is.
    #[tokio::test]
    async fn deletes_a_commit_the_workspace_isnt_on() -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let (mut ws, [main_first, main_second, feature_first], server) = workspace_with_commits().await?;
        let feature = BranchCommits::filter_by_commit_id(feature_first).first().exec(&mut ws.repo.db).await?.unwrap().branch_id;
        let revision = server.revision();

        delete_commit(&feature_first, &ws.dir).await?;

        assert_eq!(server.requests().await, [REVISION, &delete_request(feature_first), &sync_from(revision)]);
        assert_eq!(commits(&mut ws).await?.into_iter().map(|(commit_id, _)| commit_id).collect::<Vec<_>>(), [main_first, main_second]);
        assert_eq!(ws.repo.latest_commit(feature).await?, None);
        assert_eq!(synced_revision(&mut ws).await?, revision + 1);
        assert_workspace(&mut ws, &Parent::Commit(main_second), &second()).await
    }

    /// Where the workspace's own commit is deleted from.
    #[derive(Debug, Clone, Copy)]
    enum OwnCommit {
        /// `main`'s second commit, after its first.
        AfterAnother,
        /// `main`'s only commit.
        Only,
        /// The first commit on a branch made from `main`'s commit.
        FirstOnABranch,
    }

    /// The workspace on the deleted commit is moved back to what came before it (the commit before it on its branch, or
    /// the branch itself when it was the first) before the server is asked, with that commit's files on disk.
    #[rstest]
    #[case::after_another(OwnCommit::AfterAnother)]
    #[case::the_only_commit(OwnCommit::Only)]
    #[case::the_first_on_a_branch(OwnCommit::FirstOnABranch)]
    #[tokio::test]
    async fn moves_the_workspace_off_its_own_commit(#[case] own: OwnCommit) -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let mut ws = TestWorkspace::with_tree(&first()).await?;
        let main = ws.repo.main;
        let main_first = ws.repo.latest_commit(main).await?.unwrap();
        let (deleted, moved_to, tree) = match own {
            OwnCommit::AfterAnother => (ws.repo.commit(main, &second()).await?, Parent::Commit(main_first), first()),
            OwnCommit::Only => (main_first, Parent::Branch(main), Tree::new()),
            OwnCommit::FirstOnABranch => {
                let feature = ws.repo.branch("feature", Parent::Commit(main_first)).await?;
                (ws.repo.commit(feature, &second()).await?, Parent::Branch(feature), first())
            },
        };
        ws.reset_to(Parent::Commit(deleted)).await?;
        let server = CommitServer::start(&mut ws).await?;
        let revision = server.revision();

        delete_commit(&deleted, &ws.dir).await?;

        assert_eq!(server.requests().await, [REVISION, &delete_request(deleted), &sync_from(revision)]);
        assert!(!commits(&mut ws).await?.iter().any(|(commit_id, _)| *commit_id == deleted));
        assert_eq!(synced_revision(&mut ws).await?, revision + 1);
        assert_workspace(&mut ws, &moved_to, &tree).await
    }

    /// A file the deleted commit's `.pvcsignore` ignored isn't ignored once the workspace is moved back, so it becomes
    /// pending, as switching there would make it.
    #[tokio::test]
    async fn what_the_deleted_commits_rules_ignored_becomes_pending() -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let mut ws = TestWorkspace::with_tree(&first()).await?;
        let main = ws.repo.main;
        let main_first = ws.repo.latest_commit(main).await?.unwrap();
        let ignoring = ws.repo.commit(main, &first().file(".pvcsignore", "*.log\n")).await?;
        ws.reset_to(Parent::Commit(ignoring)).await?;
        ws.write("b/debug.log", "log")?;
        refresh_pending(&ws.dir).await?;
        assert!(ws.pending().await?.is_empty(), "{:?}", ws.pending().await?);
        let server = CommitServer::start(&mut ws).await?;

        let revision = server.revision();

        delete_commit(&ignoring, &ws.dir).await?;

        assert_eq!(server.requests().await, [REVISION, &delete_request(ignoring), &sync_from(revision)]);
        assert_eq!(ws.workspace().await?.working_parent, Parent::Commit(main_first));
        assert_eq!(ws.disk_tree()?, first().file("b/debug.log", "log"));
        assert_eq!(ws.pending().await?, ["b/debug.log: Add"]);
        ws.check_disk().await
    }

    /// The workspace's repository is synced first when the server is ahead, and the delete comes after.
    #[tokio::test]
    async fn syncs_first_when_the_server_is_ahead() -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let (mut ws, [main_first, main_second, feature_first], server) = workspace_with_commits().await?;
        let revision = server.revision();
        let other = server.state().create_branch("other", Parent::Commit(main_first));

        delete_commit(&feature_first, &ws.dir).await?;

        assert_eq!(server.requests().await, [REVISION, &sync_from(revision), &delete_request(feature_first), &sync_from(revision + 1)]);
        assert!(Branch::filter_by_branch_id(other).first().exec(&mut ws.repo.db).await?.is_some());
        assert_eq!(commits(&mut ws).await?.into_iter().map(|(commit_id, _)| commit_id).collect::<Vec<_>>(), [main_first, main_second]);
        assert_eq!(synced_revision(&mut ws).await?, revision + 2);
        assert_workspace(&mut ws, &Parent::Commit(main_second), &second()).await
    }

    /// What the workspace's repository says stops it is refused before the server is asked to delete it, and before
    /// the workspace is moved off it.
    #[rstest]
    #[case::not_the_latest(NOT_LATEST)]
    #[case::a_branch_made_from_it(CHILDREN)]
    #[case::merged_from(MERGED_FROM)]
    #[case::a_lock_retained(LOCKS)]
    #[tokio::test]
    async fn a_blocker_is_refused_before_the_server_is_asked(#[case] blocker: &str) -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let mut ws = TestWorkspace::with_tree(&first()).await?;
        let main = ws.repo.main;
        let commit_id = ws.repo.latest_commit(main).await?.unwrap();
        match blocker {
            NOT_LATEST => { ws.repo.commit(main, &second()).await?; },
            CHILDREN => { ws.repo.branch("child", Parent::Commit(commit_id)).await?; },
            MERGED_FROM => {
                let other = ws.repo.branch("other", Parent::Branch(main)).await?;
                ws.repo.merge_commit(other, commit_id, &first()).await?;
            },
            LOCKS => {
                let other = ws.repo.branch("other", Parent::Branch(main)).await?;
                ws.repo.retained_lock("a.txt", other, commit_id).await?;
            },
            _ => unreachable!(),
        }
        let before = commits(&mut ws).await?;
        let server = CommitServer::start(&mut ws).await?;

        let err = delete_commit(&commit_id, &ws.dir).await.unwrap_err();

        assert_eq!(err.to_string(), blocker);
        assert_eq!(server.requests().await, [REVISION]);
        assert_eq!(commits(&mut ws).await?, before);
        assert_workspace(&mut ws, &Parent::Commit(commit_id), &first()).await
    }

    /// A blocker someone else made since the last sync is found, as the workspace syncs first.
    #[rstest]
    #[case::a_commit_after_it(NOT_LATEST)]
    #[case::a_branch_made_from_it(CHILDREN)]
    #[tokio::test]
    async fn a_blocker_made_since_the_last_sync_is_refused(#[case] blocker: &str) -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let (mut ws, [_, main_second, _], server) = workspace_with_commits().await?;
        let revision = server.revision();
        match blocker {
            NOT_LATEST => { server.state().commit_after(main_second); },
            CHILDREN => { server.state().create_branch("child", Parent::Commit(main_second)); },
            _ => unreachable!(),
        }

        let err = delete_commit(&main_second, &ws.dir).await.unwrap_err();

        assert_eq!(err.to_string(), blocker);
        assert_eq!(server.requests().await, [REVISION, &sync_from(revision)]);
        assert_eq!(synced_revision(&mut ws).await?, revision + 1);
        assert_workspace(&mut ws, &Parent::Commit(main_second), &second()).await
    }

    /// The commit the workspace is merging from can't go while the merge goes on.
    #[tokio::test]
    async fn the_commit_being_merged_from_is_refused() -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let (mut ws, incoming) = TestWorkspace::merging(&first(), &second(), &first().file("e.txt", "e")).await?;
        let working_parent = ws.workspace().await?.working_parent;
        let before = commits(&mut ws).await?;
        let server = CommitServer::start(&mut ws).await?;

        let err = delete_commit(&incoming, &ws.dir).await.unwrap_err();

        assert_eq!(err.to_string(), MERGING_FROM);
        assert_eq!(server.requests().await, [REVISION]);
        assert_eq!(commits(&mut ws).await?, before);
        assert_eq!(ws.workspace().await?.working_parent, working_parent);
        assert_eq!(ws.active_merge().await?.map(|merge| *merge.from_commit_id()), Some(incoming));
        Ok(())
    }

    /// The workspace's own commit can't go while something is pending or a merge is under way, as the workspace would
    /// have to be moved off it.
    #[rstest]
    #[case::a_pending_change(false)]
    #[case::a_merge(true)]
    #[tokio::test]
    async fn the_workspaces_commit_with_pending_changes_is_refused(#[case] merging: bool) -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let mut ws = match merging {
            true => TestWorkspace::merging(&first(), &second(), &first().file("e.txt", "e")).await?.0,
            false => {
                let ws = TestWorkspace::with_tree(&first()).await?;
                ws.write("a.txt", "changed")?;
                refresh_pending(&ws.dir).await?;
                ws
            },
        };
        let workspace = ws.workspace().await?;
        let Parent::Commit(commit_id) = workspace.working_parent else { panic!("The workspace is on a commit") };
        let pending = ws.pending().await?;
        let disk = ws.disk_tree()?;
        let before = commits(&mut ws).await?;
        let server = CommitServer::start(&mut ws).await?;

        let err = delete_commit(&commit_id, &ws.dir).await.unwrap_err();

        assert_eq!(err.to_string(), PENDING);
        assert_eq!(server.requests().await, [REVISION]);
        assert_eq!(commits(&mut ws).await?, before);
        assert_eq!(ws.workspace().await?.working_parent, Parent::Commit(commit_id));
        assert_eq!(ws.active_merge().await?.is_some(), merging);
        assert_eq!(ws.pending().await?, pending);
        assert_eq!(ws.disk_tree()?, disk);
        Ok(())
    }

    /// The server's refusal (a blocker made between the sync and the delete, say) is the error, nothing is synced, and
    /// a workspace moved off the commit is put back on it, with its files on disk.
    #[rstest]
    #[case::the_workspaces_commit_conflict(true, 409, NOT_LATEST)]
    #[case::the_workspaces_commit_not_allowed(true, 403, "Only the commit's creator can delete it")]
    #[case::another_commit(false, 409, CHILDREN)]
    #[tokio::test]
    async fn a_refusal_gives_the_servers_reason(#[case] own: bool, #[case] status: u16, #[case] reason: &str) -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let (mut ws, [_, main_second, feature_first], server) = workspace_with_commits().await?;
        let deleted = if own { main_second } else { feature_first };
        let revision = server.revision();
        let before = commits(&mut ws).await?;
        server.refuse(refused(status, reason));

        let err = delete_commit(&deleted, &ws.dir).await.unwrap_err();

        assert_eq!(err.to_string(), reason);
        assert_eq!(server.requests().await, [REVISION, &delete_request(deleted)]);
        assert_eq!(commits(&mut ws).await?, before);
        assert_eq!(synced_revision(&mut ws).await?, revision);
        assert_workspace(&mut ws, &Parent::Commit(main_second), &second()).await
    }

    #[rstest]
    #[case::the_workspaces_commit(true)]
    #[case::another_commit(false)]
    #[tokio::test]
    async fn an_error_status_with_no_reason_names_the_status(#[case] own: bool) -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let (mut ws, [_, main_second, feature_first], server) = workspace_with_commits().await?;
        let deleted = if own { main_second } else { feature_first };
        let before = commits(&mut ws).await?;
        server.refuse(ResponseTemplate::new(500));

        let err = delete_commit(&deleted, &ws.dir).await.unwrap_err();

        assert_eq!(err.to_string(), server.status_error("500 Internal Server Error", &format!("commit/{deleted}")));
        assert_eq!(server.requests().await, [REVISION, &delete_request(deleted)]);
        assert_eq!(commits(&mut ws).await?, before);
        assert_workspace(&mut ws, &Parent::Commit(main_second), &second()).await
    }

    /// A commit the workspace's repository doesn't have is refused before the server is asked to delete it.
    #[tokio::test]
    async fn an_unknown_commit_is_refused_before_the_server_is_asked() -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let (mut ws, [_, main_second, _], server) = workspace_with_commits().await?;

        let err = delete_commit(&CommitId(99), &ws.dir).await.unwrap_err();

        assert_eq!(err.to_string(), "Commit CommitId(99) has no branch");
        assert_eq!(server.requests().await, [REVISION]);
        assert_workspace(&mut ws, &Parent::Commit(main_second), &second()).await
    }

    /// Pinned: when the sync after it fails, the commit has been deleted (and the workspace moved off it) but the call
    /// fails with the sync's error, and the workspace's repository still has it until it next syncs.
    #[tokio::test]
    async fn a_failed_sync_after_is_an_error_though_the_commit_was_deleted() -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let (mut ws, [main_first, main_second, _], server) = workspace_with_commits().await?;
        let revision = server.revision();
        server.state().sync_failure = Some(ResponseTemplate::new(500));

        let err = delete_commit(&main_second, &ws.dir).await.unwrap_err();

        assert!(err.to_string().contains("500 Internal Server Error"), "{err:#}");
        assert_eq!(server.requests().await, [REVISION, &delete_request(main_second), &sync_from(revision)]);
        assert!(!server.state().commits.contains_key(&main_second));
        assert!(commits(&mut ws).await?.iter().any(|(commit_id, _)| *commit_id == main_second));
        assert_eq!(synced_revision(&mut ws).await?, revision);
        assert_workspace(&mut ws, &Parent::Commit(main_first), &first()).await?;

        // The next request syncs it
        server.state().sync_failure = None;
        edit_commit_message(&main_first, "Edited", &ws.dir).await?;
        assert!(!commits(&mut ws).await?.iter().any(|(commit_id, _)| *commit_id == main_second));
        assert_workspace(&mut ws, &Parent::Commit(main_first), &first()).await
    }
}

/// Not signed in to the workspace's server, each call fails before asking it anything.
#[tokio::test]
async fn not_signed_in_is_an_error_and_sends_nothing() -> Result<(), anyhow::Error> {
    let _home = TestHome::install()?;
    let mut ws = TestWorkspace::with_tree(&first()).await?;
    let commit_id = ws.repo.latest_commit(ws.repo.main).await?.unwrap();
    let server = CommitServer::start_signed_out(&mut ws).await?;
    let before = commits(&mut ws).await?;
    let expected = format!("You are not signed in to {}", server.server.address());

    let errors = [
        edit_commit_message(&commit_id, "Edited", &ws.dir).await.unwrap_err(),
        delete_commit(&commit_id, &ws.dir).await.unwrap_err(),
    ];

    for err in errors {
        assert_eq!(err.to_string(), expected);
    }
    assert!(server.requests().await.is_empty());
    assert_eq!(commits(&mut ws).await?, before);
    assert_workspace(&mut ws, &Parent::Commit(commit_id), &first()).await
}
