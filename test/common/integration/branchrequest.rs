//! The client's branch requests, against a mock server: `branch`, `branch_from_working_parent`, `rename_branch`,
//! `delete_branch`, and `rename_branch_name` and `delete_branch_name`, which find the branch by its full name first.
//!
//! Each asks the server for its revision first, syncing when the server is ahead (all but `rename_branch`), then sends
//! its request, then syncs to get what the server wrote. The mock answers as the server does: it keeps the server's
//! branches and revision, refuses a name the server refuses (`Branch::validate_name`), makes the change it's asked for
//! (without the server's other refusals, which a test asks for with `refuse`), and answers a sync with every change since the revision asked from. So the workspace's repository
//! ends up with the change, and the tests read it back from there.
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
        branch::{branch, branch_from_working_parent, delete_branch, delete_branch_name, rename_branch, rename_branch_name},
        sessionstore::save_session,
    },
    clientargs::SyncResponse,
    db::{
        branch::{Branch, BranchId},
        onetomany::branchparents::{BranchParents, Parent},
        repository::{Repository, RepositoryId},
        user::UserId,
    },
    testing::{TestHome, TestWorkspace, Tree, sync::sync_frame},
};
use jiff::Timestamp;
use rstest::rstest;
use serde_json::{Value, json};
use uuid::Uuid;
use wiremock::{Mock, MockServer, Request, Respond, ResponseTemplate, matchers::any};

/// The access token of the session saved for the mock server, which every request must carry.
const TOKEN: &str = "access";

/// The server's refusals, as `server/src/db/op/branch.rs` gives them.
const NAME_TAKEN: &str = "A branch with that name already exists under this parent";
const PARENT_GONE: &str = "The branch's parent no longer exists";
const NO_NAME: &str = "Enter a branch name";
const SLASH: &str = "Branch names can't contain /, which separates the names in a full name like main/feature";

/// The client's own refusals to delete a branch, as `get_branch_delete_blocker` gives them.
const WORKSPACE: &str = "The workspace is on this branch, so switch to another branch before deleting it";
const ROOT: &str = "The root branch can't be deleted";
const COMMITS: &str = "This branch has commits and cannot be deleted";
const CHILDREN: &str = "This branch has child branches and cannot be deleted";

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

fn tree() -> Tree {
    Tree::new().file("a.txt", "a")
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
    /// The rows each change wrote, one sync response each, at the revision it bumped the repository to.
    changes: Vec<SyncResponse>,
    /// Who the server takes the requests to be from: the signed in user.
    user_id: UserId,
    /// What the server answers a branch request with, instead of making the change.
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

    /// Renames a branch as `rename_branch` does.
    fn rename_branch(&mut self, branch_id: BranchId, name: &str) {
        let renamed = self.branches[&branch_id].clone();
        let change = self.change();
        let branch = Branch { name: name.to_owned(), revision: change.repository.revision, ..renamed };
        change.branches.push(branch.clone());
        self.branches.insert(branch_id, branch);
    }

    /// Deletes a branch as `delete_branch` does.
    fn delete_branch(&mut self, branch_id: BranchId) {
        self.change().deleted_branches.push(branch_id);
        self.branches.remove(&branch_id);
    }

    /// What a client at `since_revision` is sent.
    fn sync(&self, since_revision: u64) -> SyncResponse {
        let mut sync = no_changes(self.repository.clone());
        for change in self.changes.iter().filter(|change| change.repository.revision > since_revision) {
            sync.branches.extend(change.branches.iter().cloned());
            sync.branch_parents.extend(change.branch_parents.iter().cloned());
            sync.deleted_branches.extend(change.deleted_branches.iter().copied());
        }
        sync
    }

    /// Answers a branch request: a refusal if there is one, otherwise the change, made as the server makes it, or refused
    /// as the server refuses a name.
    fn branch_request(&mut self, request: &Request) -> ResponseTemplate {
        if let Some(refusal) = &self.refusal {
            return refusal.clone();
        }
        let body = || serde_json::from_slice::<Value>(&request.body).expect("The body is JSON");
        match (request.method.as_str(), request.url.path()) {
            ("POST", "/api/v1/branch") => {
                let body = body();
                let parent = serde_json::from_value(body["working_parent"].clone()).expect("A parent is sent");
                let name = body["name"].as_str().expect("A name is sent");
                if let Err(reason) = Branch::validate_name(name) {
                    return refused(400, reason);
                }
                let branch_id = self.create_branch(name, parent);
                ResponseTemplate::new(200).set_body_json(branch_id)
            },
            ("PATCH", "/api/v1/branch/name") => {
                let body = body();
                let branch_id = serde_json::from_value(body["branch_id"].clone()).expect("A branch is sent");
                let name = body["name"].as_str().expect("A name is sent");
                if let Err(reason) = Branch::validate_name(name) {
                    return refused(400, reason);
                }
                self.rename_branch(branch_id, name);
                ResponseTemplate::new(200)
            },
            ("DELETE", path) => {
                let id = path.strip_prefix("/api/v1/branch/").expect("A branch is deleted");
                self.delete_branch(BranchId(Uuid::parse_str(id).expect("The branch is a UUID")));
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
            ("POST", "/api/v1/branch") | ("PATCH", "/api/v1/branch/name") => state.branch_request(request),
            ("DELETE", path) if path.starts_with("/api/v1/branch/") => state.branch_request(request),
            _ => ResponseTemplate::new(404),
        }
    }
}

/// A mock server for `ws`'s repository, with the branches and revision the workspace has.
struct BranchServer {
    server: MockServer,
    state: Arc<Mutex<State>>,
}

impl BranchServer {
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

    /// Has the server answer the next branch request with `response`, making no change.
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

    /// The JSON body of each request to `path`, in order.
    async fn body_of_each(&self, path: &str) -> Vec<Value> {
        let requests = self.server.received_requests().await.expect("requests are recorded");
        requests.iter()
            .filter(|request| request.url.path() == path)
            .map(|request| serde_json::from_slice(&request.body).expect("The body is JSON"))
            .collect()
    }

    /// The error a request to `endpoint` with an error status and no message gives.
    fn status_error(&self, reason: &str, endpoint: &str) -> String {
        format!("HTTP status {reason} for url (http://{}/api/v1/{endpoint})", self.server.address())
    }
}

/// The full name of every branch in the workspace's repository, sorted.
async fn branch_names(ws: &mut TestWorkspace) -> Result<Vec<String>, anyhow::Error> {
    let mut names = vec![];
    for branch in Branch::all().exec(&mut ws.repo.db).await? {
        names.push(branch.branch_id.get_full_branch_name(&mut ws.repo.db).await?);
    }
    names.sort();
    Ok(names)
}

/// The full name of `branch_id` in the workspace's repository.
async fn branch_name(ws: &mut TestWorkspace, branch_id: BranchId) -> Result<String, anyhow::Error> {
    branch_id.get_full_branch_name(&mut ws.repo.db).await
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
const POST_BRANCH: &str = "POST /api/v1/branch";
const PATCH_NAME: &str = "PATCH /api/v1/branch/name";

fn delete_request(branch_id: BranchId) -> String {
    format!("DELETE /api/v1/branch/{branch_id}")
}

/// A workspace on `main`'s only commit, with a branch `feature` made from `main` (before the commit), and a mock
/// server for it.
async fn workspace_with_feature() -> Result<(TestWorkspace, BranchId, BranchServer), anyhow::Error> {
    let mut ws = TestWorkspace::with_tree(&tree()).await?;
    let feature = ws.repo.branch("feature", Parent::Branch(ws.repo.main)).await?;
    let server = BranchServer::start(&mut ws).await?;
    Ok((ws, feature, server))
}

/// Checks the workspace is still where it was, with nothing pending, as a branch request doesn't touch it.
async fn assert_workspace_untouched(ws: &TestWorkspace, working_parent: &Parent) -> Result<(), anyhow::Error> {
    assert_eq!(&ws.workspace().await?.working_parent, working_parent);
    assert!(ws.pending().await?.is_empty(), "{:?}", ws.pending().await?);
    assert_eq!(ws.disk_tree()?, tree());
    Ok(())
}

mod branch {
    use super::*;

    /// What a branch is made from, in a workspace on `main`'s second commit with a branch `feature` made from `main`.
    #[derive(Debug, Clone, Copy)]
    enum From {
        Main,
        LatestCommit,
        OlderCommit,
        Feature,
    }

    /// Makes a branch `new` from each kind of parent: the server's branch is synced, with the parent sent, and the
    /// workspace stays where it is.
    #[rstest]
    #[case::from_a_branch(From::Main, "main/new")]
    #[case::from_the_latest_commit(From::LatestCommit, "main/new")]
    #[case::from_an_older_commit(From::OlderCommit, "main/new")]
    #[case::from_another_branch(From::Feature, "main/feature/new")]
    #[tokio::test]
    async fn makes_the_branch_the_server_sends(#[case] from: From, #[case] full_name: &str) -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let mut ws = TestWorkspace::with_tree(&Tree::new().file("a.txt", "old")).await?;
        let main = ws.repo.main;
        let older = ws.repo.latest_commit(main).await?.unwrap();
        let latest = ws.repo.commit(main, &tree()).await?;
        ws.reset_to(Parent::Commit(latest)).await?;
        let feature = ws.repo.branch("feature", Parent::Branch(main)).await?;
        let parent = match from {
            From::Main => Parent::Branch(main),
            From::LatestCommit => Parent::Commit(latest),
            From::OlderCommit => Parent::Commit(older),
            From::Feature => Parent::Branch(feature),
        };
        let server = BranchServer::start(&mut ws).await?;
        let revision = server.revision();

        let branch_id = branch(&parent, "new", &ws.dir).await?;

        assert_eq!(server.requests().await, [REVISION, POST_BRANCH, &sync_from(revision)]);
        let body = server.body("/api/v1/branch").await;
        assert_eq!(body["name"], "new");
        assert_eq!(serde_json::from_value::<Parent>(body["working_parent"].clone())?, parent);
        assert!(server.state().branches.contains_key(&branch_id), "Not the server's branch");
        assert_eq!(branch_name(&mut ws, branch_id).await?, full_name);
        let branch_parent = BranchParents::filter_by_branch_id(branch_id).first().exec(&mut ws.repo.db).await?.expect("The branch has a parent");
        assert_eq!(branch_parent.parent, parent);
        assert_eq!(synced_revision(&mut ws).await?, revision + 1);
        assert_workspace_untouched(&ws, &Parent::Commit(latest)).await
    }

    /// A workspace with no commits is on `main` itself.
    #[tokio::test]
    async fn makes_a_branch_from_a_branch_with_no_commits() -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let mut ws = TestWorkspace::new().await?;
        let main = ws.repo.main;
        let server = BranchServer::start(&mut ws).await?;

        let branch_id = branch(&Parent::Branch(main), "new", &ws.dir).await?;

        assert_eq!(branch_name(&mut ws, branch_id).await?, "main/new");
        assert_eq!(ws.workspace().await?.working_parent, Parent::Branch(main));
        assert_eq!(server.requests().await.len(), 3);
        Ok(())
    }

    /// When the server is ahead, the workspace syncs before making the branch, and again from the new revision after.
    #[tokio::test]
    async fn syncs_first_when_the_server_is_ahead() -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let (mut ws, _, server) = workspace_with_feature().await?;
        let main = ws.repo.main;
        let revision = server.revision();
        server.state().create_branch("other", Parent::Branch(main));

        let branch_id = branch(&Parent::Branch(main), "new", &ws.dir).await?;

        assert_eq!(server.requests().await, [REVISION, &sync_from(revision), POST_BRANCH, &sync_from(revision + 1)]);
        assert_eq!(branch_name(&mut ws, branch_id).await?, "main/new");
        assert_eq!(branch_names(&mut ws).await?, ["main", "main/feature", "main/new", "main/other"]);
        assert_eq!(synced_revision(&mut ws).await?, revision + 2);
        Ok(())
    }

    /// The server's reason for refusing is the error, and nothing is synced.
    #[rstest]
    #[case::name_taken(409, NAME_TAKEN)]
    #[case::parent_gone(400, PARENT_GONE)]
    #[case::not_allowed(403, "You aren't allowed to create branches")]
    #[tokio::test]
    async fn a_refusal_gives_the_servers_reason(#[case] status: u16, #[case] reason: &str) -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let (mut ws, _, server) = workspace_with_feature().await?;
        let main = ws.repo.main;
        let working_parent = ws.workspace().await?.working_parent;
        let revision = server.revision();
        server.refuse(refused(status, reason));

        let err = branch(&Parent::Branch(main), "feature", &ws.dir).await.unwrap_err();

        assert_eq!(err.to_string(), reason);
        assert_eq!(server.requests().await, [REVISION, POST_BRANCH]);
        assert_eq!(branch_names(&mut ws).await?, ["main", "main/feature"]);
        assert_eq!(synced_revision(&mut ws).await?, revision);
        assert_workspace_untouched(&ws, &working_parent).await
    }

    /// A name the server refuses (empty, or with a `/`, which would make the full name read as more branches) gives its
    /// reason, and nothing is synced.
    #[rstest]
    #[case::empty("", NO_NAME)]
    #[case::a_slash_inside("a/x", SLASH)]
    #[case::a_full_name("main/new", SLASH)]
    #[case::a_slash_after("new/", SLASH)]
    #[tokio::test]
    async fn a_name_the_server_refuses_gives_its_reason(#[case] name: &str, #[case] reason: &str) -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let (mut ws, _, server) = workspace_with_feature().await?;
        let main = ws.repo.main;
        let revision = server.revision();

        let err = branch(&Parent::Branch(main), name, &ws.dir).await.unwrap_err();
        assert_eq!(err.to_string(), reason);
        let err = branch_from_working_parent(name, &ws.dir).await.unwrap_err();
        assert_eq!(err.to_string(), reason);

        assert_eq!(server.requests().await, [REVISION, POST_BRANCH, REVISION, POST_BRANCH]);
        assert_eq!(server.body_of_each("/api/v1/branch").await.iter().map(|body| body["name"].clone()).collect::<Vec<_>>(), [json!(name), json!(name)]);
        assert_eq!(branch_names(&mut ws).await?, ["main", "main/feature"]);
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
        let (mut ws, _, server) = workspace_with_feature().await?;
        server.refuse(ResponseTemplate::new(status));

        let err = branch(&Parent::Branch(ws.repo.main), "new", &ws.dir).await.unwrap_err();

        assert_eq!(err.to_string(), server.status_error(reason, "branch"));
        assert_eq!(server.requests().await, [REVISION, POST_BRANCH]);
        assert_eq!(branch_names(&mut ws).await?, ["main", "main/feature"]);
        Ok(())
    }

    /// Pinned: when the sync after it fails, the branch has been made but the call fails with the sync's error, and the
    /// workspace's repository doesn't have it until it next syncs.
    #[tokio::test]
    async fn a_failed_sync_after_is_an_error_though_the_branch_was_made() -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let (mut ws, _, server) = workspace_with_feature().await?;
        let main = ws.repo.main;
        let revision = server.revision();
        server.state().sync_failure = Some(ResponseTemplate::new(500));

        let err = branch(&Parent::Branch(main), "new", &ws.dir).await.unwrap_err();

        assert!(err.to_string().contains("500 Internal Server Error"), "{err:#}");
        assert_eq!(server.requests().await, [REVISION, POST_BRANCH, &sync_from(revision)]);
        assert_eq!(server.state().branches.len(), 3);
        assert_eq!(branch_names(&mut ws).await?, ["main", "main/feature"]);
        assert_eq!(synced_revision(&mut ws).await?, revision);

        // The next request syncs it
        server.state().sync_failure = None;
        branch(&Parent::Branch(main), "next", &ws.dir).await?;
        assert_eq!(branch_names(&mut ws).await?, ["main", "main/feature", "main/new", "main/next"]);
        Ok(())
    }
}

mod branch_from_working_parent {
    use super::*;

    /// The branch is made from the workspace's working parent: `main` itself before any commit, or the commit it's on.
    #[rstest]
    #[case::on_a_branch_with_no_commits(None)]
    #[case::on_the_latest_commit(Some(1))]
    #[case::on_an_older_commit(Some(0))]
    #[tokio::test]
    async fn makes_the_branch_from_the_working_parent(#[case] commit: Option<usize>) -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let mut ws = TestWorkspace::new().await?;
        let main = ws.repo.main;
        let commits = [ws.repo.commit(main, &Tree::new().file("a.txt", "old")).await?, ws.repo.commit(main, &tree()).await?];
        let working_parent = match commit {
            Some(commit) => Parent::Commit(commits[commit]),
            None => Parent::Branch(main),
        };
        ws.reset_to(working_parent.clone()).await?;
        let server = BranchServer::start(&mut ws).await?;
        let revision = server.revision();

        branch_from_working_parent("new", &ws.dir).await?;

        assert_eq!(server.requests().await, [REVISION, POST_BRANCH, &sync_from(revision)]);
        let body = server.body("/api/v1/branch").await;
        assert_eq!(body["name"], "new");
        assert_eq!(serde_json::from_value::<Parent>(body["working_parent"].clone())?, working_parent);
        assert_eq!(branch_names(&mut ws).await?, ["main", "main/new"]);
        let new = *server.state().branches.iter().find(|(_, branch)| branch.name == "new").unwrap().0;
        let branch_parent = BranchParents::filter_by_branch_id(new).first().exec(&mut ws.repo.db).await?.expect("The branch has a parent");
        assert_eq!(branch_parent.parent, working_parent);
        assert_eq!(ws.workspace().await?.working_parent, working_parent);
        Ok(())
    }

    #[tokio::test]
    async fn a_refusal_gives_the_servers_reason() -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let (mut ws, _, server) = workspace_with_feature().await?;
        let working_parent = ws.workspace().await?.working_parent;
        server.refuse(refused(409, NAME_TAKEN));

        let err = branch_from_working_parent("feature", &ws.dir).await.unwrap_err();

        assert_eq!(err.to_string(), NAME_TAKEN);
        assert_eq!(server.requests().await, [REVISION, POST_BRANCH]);
        assert_eq!(branch_names(&mut ws).await?, ["main", "main/feature"]);
        assert_workspace_untouched(&ws, &working_parent).await
    }
}

mod rename_branch {
    use super::*;

    /// The branch is renamed, and a branch made from it is under the new name. The revision isn't asked for first.
    #[tokio::test]
    async fn renames_the_branch() -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        let working_parent = ws.workspace().await?.working_parent;
        let feature = ws.repo.branch("feature", Parent::Branch(ws.repo.main)).await?;
        ws.repo.branch("sub", Parent::Branch(feature)).await?;
        let server = BranchServer::start(&mut ws).await?;
        let revision = server.revision();

        rename_branch(&feature, "renamed", &ws.dir).await?;

        assert_eq!(server.requests().await, [PATCH_NAME, &sync_from(revision)]);
        assert_eq!(server.body("/api/v1/branch/name").await, json!({ "branch_id": feature, "name": "renamed" }));
        assert_eq!(branch_names(&mut ws).await?, ["main", "main/renamed", "main/renamed/sub"]);
        assert_eq!(synced_revision(&mut ws).await?, revision + 1);
        assert_workspace_untouched(&ws, &working_parent).await
    }

    /// The branch the workspace is on can be renamed: the workspace stays on it.
    #[tokio::test]
    async fn renames_the_workspaces_branch() -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        let main = ws.repo.main;
        let working_parent = ws.workspace().await?.working_parent;
        let server = BranchServer::start(&mut ws).await?;

        rename_branch(&main, "trunk", &ws.dir).await?;

        assert_eq!(branch_names(&mut ws).await?, ["trunk"]);
        assert_eq!(server.requests().await.len(), 2);
        assert_workspace_untouched(&ws, &working_parent).await
    }

    /// What someone else changed since the last sync comes with the rename.
    #[tokio::test]
    async fn the_sync_after_brings_other_changes() -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let (mut ws, feature, server) = workspace_with_feature().await?;
        let revision = server.revision();
        server.state().create_branch("other", Parent::Branch(ws.repo.main));

        rename_branch(&feature, "renamed", &ws.dir).await?;

        assert_eq!(server.requests().await, [PATCH_NAME, &sync_from(revision)]);
        assert_eq!(branch_names(&mut ws).await?, ["main", "main/other", "main/renamed"]);
        assert_eq!(synced_revision(&mut ws).await?, revision + 2);
        Ok(())
    }

    #[rstest]
    #[case::name_taken(409, NAME_TAKEN)]
    #[case::not_allowed(403, "Only the branch's creator can rename it")]
    #[tokio::test]
    async fn a_refusal_gives_the_servers_reason(#[case] status: u16, #[case] reason: &str) -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let (mut ws, feature, server) = workspace_with_feature().await?;
        let revision = server.revision();
        server.refuse(refused(status, reason));

        let err = rename_branch(&feature, "main", &ws.dir).await.unwrap_err();

        assert_eq!(err.to_string(), reason);
        assert_eq!(server.requests().await, [PATCH_NAME]);
        assert_eq!(branch_names(&mut ws).await?, ["main", "main/feature"]);
        assert_eq!(synced_revision(&mut ws).await?, revision);
        Ok(())
    }

    /// A name the server refuses gives its reason, for the root too, and nothing is synced.
    #[rstest]
    #[case::empty("", NO_NAME)]
    #[case::a_slash_inside("a/x", SLASH)]
    #[case::a_full_name("main/renamed", SLASH)]
    #[tokio::test]
    async fn a_name_the_server_refuses_gives_its_reason(#[case] name: &str, #[case] reason: &str) -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let (mut ws, feature, server) = workspace_with_feature().await?;
        let main = ws.repo.main;
        let revision = server.revision();

        for branch_id in [feature, main] {
            let err = rename_branch(&branch_id, name, &ws.dir).await.unwrap_err();
            assert_eq!(err.to_string(), reason);
        }
        let err = rename_branch_name("main/feature", name, &ws.dir).await.unwrap_err();
        assert_eq!(err.to_string(), reason);

        assert_eq!(server.requests().await, [PATCH_NAME, PATCH_NAME, REVISION, PATCH_NAME]);
        assert_eq!(branch_names(&mut ws).await?, ["main", "main/feature"]);
        assert_eq!(synced_revision(&mut ws).await?, revision);
        Ok(())
    }

    #[tokio::test]
    async fn an_error_status_with_no_reason_names_the_status() -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let (mut ws, feature, server) = workspace_with_feature().await?;
        server.refuse(ResponseTemplate::new(500));

        let err = rename_branch(&feature, "renamed", &ws.dir).await.unwrap_err();

        assert_eq!(err.to_string(), server.status_error("500 Internal Server Error", "branch/name"));
        assert_eq!(server.requests().await, [PATCH_NAME]);
        assert_eq!(branch_names(&mut ws).await?, ["main", "main/feature"]);
        Ok(())
    }
}

mod delete_branch {
    use super::*;

    /// The branch is deleted from the workspace's repository, rows and all, and the workspace stays where it is.
    #[tokio::test]
    async fn deletes_the_branch() -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let (mut ws, feature, server) = workspace_with_feature().await?;
        let working_parent = ws.workspace().await?.working_parent;
        let revision = server.revision();

        delete_branch(&feature, &ws.dir).await?;

        assert_eq!(server.requests().await, [REVISION, &delete_request(feature), &sync_from(revision)]);
        assert_eq!(branch_names(&mut ws).await?, ["main"]);
        assert!(BranchParents::filter_by_branch_id(feature).first().exec(&mut ws.repo.db).await?.is_none());
        assert_eq!(synced_revision(&mut ws).await?, revision + 1);
        assert_workspace_untouched(&ws, &working_parent).await
    }

    /// A branch made from a commit, which `main` has.
    #[tokio::test]
    async fn deletes_a_branch_made_from_a_commit() -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        let commit = ws.repo.latest_commit(ws.repo.main).await?.unwrap();
        let from_commit = ws.repo.branch("from-commit", Parent::Commit(commit)).await?;
        let server = BranchServer::start(&mut ws).await?;
        let revision = server.revision();

        delete_branch(&from_commit, &ws.dir).await?;

        assert_eq!(server.requests().await, [REVISION, &delete_request(from_commit), &sync_from(revision)]);
        assert_eq!(branch_names(&mut ws).await?, ["main"]);
        Ok(())
    }

    /// What the workspace's repository says stops it is refused before the server is asked to delete it.
    #[rstest]
    #[case::the_workspaces_branch("feature-workspace", WORKSPACE)]
    #[case::the_root_branch("main", ROOT)]
    #[case::a_branch_with_commits("feature-commit", COMMITS)]
    #[case::a_branch_with_a_child("feature-child", CHILDREN)]
    #[tokio::test]
    async fn a_blocker_is_refused_before_the_server_is_asked(#[case] which: &str, #[case] blocker: &str) -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let (mut ws, feature, _) = workspace_with_feature().await?;
        let main = ws.repo.main;
        let other = ws.repo.branch("other", Parent::Branch(main)).await?;
        let branch_id = match which {
            "feature-workspace" => {
                ws.reset_to(Parent::Branch(feature)).await?;
                feature
            },
            "main" => {
                // On another branch, so it's not refused as the workspace's
                ws.reset_to(Parent::Branch(other)).await?;
                main
            },
            "feature-commit" => {
                ws.repo.commit(feature, &tree()).await?;
                feature
            },
            "feature-child" => {
                ws.repo.branch("child", Parent::Branch(feature)).await?;
                feature
            },
            _ => unreachable!(),
        };
        let working_parent = ws.workspace().await?.working_parent;
        let names = branch_names(&mut ws).await?;
        let server = BranchServer::start(&mut ws).await?;

        let err = delete_branch(&branch_id, &ws.dir).await.unwrap_err();

        assert_eq!(err.to_string(), blocker);
        assert_eq!(server.requests().await, [REVISION]);
        assert_eq!(branch_names(&mut ws).await?, names);
        assert_eq!(ws.workspace().await?.working_parent, working_parent);
        Ok(())
    }

    /// A blocker someone else made since the last sync is found, as the workspace syncs first.
    #[tokio::test]
    async fn a_blocker_made_since_the_last_sync_is_refused() -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let (mut ws, feature, server) = workspace_with_feature().await?;
        let revision = server.revision();
        server.state().create_branch("child", Parent::Branch(feature));

        let err = delete_branch(&feature, &ws.dir).await.unwrap_err();

        assert_eq!(err.to_string(), CHILDREN);
        assert_eq!(server.requests().await, [REVISION, &sync_from(revision)]);
        assert_eq!(branch_names(&mut ws).await?, ["main", "main/feature", "main/feature/child"]);
        Ok(())
    }

    /// A branch someone else deleted since the last sync (shown by the GUI from before) is refused as gone, not as the
    /// root branch, which it used to be taken for, having no parent once synced.
    #[tokio::test]
    async fn a_branch_deleted_since_the_last_sync_is_refused_as_gone() -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let (mut ws, feature, server) = workspace_with_feature().await?;
        let revision = server.revision();
        server.state().delete_branch(feature);

        let err = delete_branch(&feature, &ws.dir).await.unwrap_err();

        assert_eq!(err.to_string(), "The branch no longer exists");
        assert_eq!(server.requests().await, [REVISION, &sync_from(revision)]);
        assert_eq!(branch_names(&mut ws).await?, ["main"]);
        Ok(())
    }

    /// The server's refusal (a blocker made between the sync and the delete, say) is the error, and nothing is synced.
    #[rstest]
    #[case::conflict(409, COMMITS)]
    #[case::not_allowed(403, "Only the branch's creator can delete it")]
    #[tokio::test]
    async fn a_refusal_gives_the_servers_reason(#[case] status: u16, #[case] reason: &str) -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let (mut ws, feature, server) = workspace_with_feature().await?;
        let revision = server.revision();
        server.refuse(refused(status, reason));

        let err = delete_branch(&feature, &ws.dir).await.unwrap_err();

        assert_eq!(err.to_string(), reason);
        assert_eq!(server.requests().await, [REVISION, &delete_request(feature)]);
        assert_eq!(branch_names(&mut ws).await?, ["main", "main/feature"]);
        assert_eq!(synced_revision(&mut ws).await?, revision);
        Ok(())
    }

    #[tokio::test]
    async fn an_error_status_with_no_reason_names_the_status() -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let (mut ws, feature, server) = workspace_with_feature().await?;
        server.refuse(ResponseTemplate::new(500));

        let err = delete_branch(&feature, &ws.dir).await.unwrap_err();

        assert_eq!(err.to_string(), server.status_error("500 Internal Server Error", &format!("branch/{feature}")));
        assert_eq!(server.requests().await, [REVISION, &delete_request(feature)]);
        assert_eq!(branch_names(&mut ws).await?, ["main", "main/feature"]);
        Ok(())
    }
}

/// `rename_branch_name` and `delete_branch_name`, which find the branch by its full name (`main/feature/sub`) in the
/// workspace's repository, after syncing it.
mod by_name {
    use super::*;

    /// Branches `main/a/x` and `main/b/x` (the same name under different parents), and `main/c`, made from `main`'s
    /// commit; a workspace on that commit.
    async fn workspace_with_branches() -> Result<(TestWorkspace, HashMap<&'static str, BranchId>, BranchServer), anyhow::Error> {
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        let main = ws.repo.main;
        let commit = ws.repo.latest_commit(main).await?.unwrap();
        let a = ws.repo.branch("a", Parent::Branch(main)).await?;
        let b = ws.repo.branch("b", Parent::Branch(main)).await?;
        let a_x = ws.repo.branch("x", Parent::Branch(a)).await?;
        let b_x = ws.repo.branch("x", Parent::Branch(b)).await?;
        let c = ws.repo.branch("c", Parent::Commit(commit)).await?;
        let server = BranchServer::start(&mut ws).await?;
        let branches = HashMap::from([("main", main), ("main/a", a), ("main/b", b), ("main/a/x", a_x), ("main/b/x", b_x), ("main/c", c)]);
        Ok((ws, branches, server))
    }

    const NAMES: [&str; 6] = ["main", "main/a", "main/a/x", "main/b", "main/b/x", "main/c"];

    /// The branch with that full name is renamed, and no other.
    #[rstest]
    #[case::the_root("main", ["trunk", "trunk/a", "trunk/a/x", "trunk/b", "trunk/b/x", "trunk/c"])]
    #[case::a_child("main/a", ["main", "main/b", "main/b/x", "main/c", "main/renamed", "main/renamed/x"])]
    #[case::one_of_two_with_its_name("main/b/x", ["main", "main/a", "main/a/x", "main/b", "main/b/renamed", "main/c"])]
    #[case::made_from_a_commit("main/c", ["main", "main/a", "main/a/x", "main/b", "main/b/x", "main/renamed"])]
    #[tokio::test]
    async fn rename_finds_the_branch_by_its_full_name(#[case] full_name: &str, #[case] expected: [&str; 6]) -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let (mut ws, branches, server) = workspace_with_branches().await?;
        let revision = server.revision();
        let new_name = if full_name == "main" { "trunk" } else { "renamed" };

        rename_branch_name(full_name, new_name, &ws.dir).await?;

        assert_eq!(server.requests().await, [REVISION, PATCH_NAME, &sync_from(revision)]);
        assert_eq!(server.body("/api/v1/branch/name").await, json!({ "branch_id": branches[full_name], "name": new_name }));
        assert_eq!(branch_names(&mut ws).await?, expected);
        Ok(())
    }

    /// The branch with that full name is deleted, and no other. The revision is asked for twice: once to find the
    /// branch, once by `delete_branch`.
    #[rstest]
    #[case::a_child("main/a/x")]
    #[case::one_of_two_with_its_name("main/b/x")]
    #[case::made_from_a_commit("main/c")]
    #[tokio::test]
    async fn delete_finds_the_branch_by_its_full_name(#[case] full_name: &str) -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let (mut ws, branches, server) = workspace_with_branches().await?;
        let revision = server.revision();

        delete_branch_name(full_name, &ws.dir).await?;

        assert_eq!(server.requests().await, [REVISION, REVISION, &delete_request(branches[full_name]), &sync_from(revision)]);
        let expected = NAMES.into_iter().filter(|name| *name != full_name).collect::<Vec<_>>();
        assert_eq!(branch_names(&mut ws).await?, expected);
        Ok(())
    }

    /// A name no branch has in full is refused before the server is asked to change anything.
    #[rstest]
    #[case::unknown("nope")]
    #[case::unknown_under_main("main/nope")]
    #[case::not_the_full_name("a")]
    #[case::not_the_full_name_of_a_child("a/x")]
    #[case::under_the_wrong_parent("main/c/x")]
    #[case::with_a_slash_after("main/a/")]
    #[case::empty("")]
    #[tokio::test]
    async fn an_unknown_name_is_refused(#[case] full_name: &str) -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let (mut ws, _, server) = workspace_with_branches().await?;
        let expected = format!("Branch {full_name} not found");

        let err = rename_branch_name(full_name, "renamed", &ws.dir).await.unwrap_err();
        assert_eq!(err.to_string(), expected);
        let err = delete_branch_name(full_name, &ws.dir).await.unwrap_err();
        assert_eq!(err.to_string(), expected);

        assert_eq!(server.requests().await, [REVISION, REVISION]);
        assert_eq!(branch_names(&mut ws).await?, NAMES);
        Ok(())
    }

    /// A branch someone else made since the last sync is found, as the workspace syncs first.
    #[tokio::test]
    async fn a_branch_made_since_the_last_sync_is_found() -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let (mut ws, branches, server) = workspace_with_branches().await?;
        let revision = server.revision();
        let new = server.state().create_branch("new", Parent::Branch(branches["main/c"]));

        rename_branch_name("main/c/new", "renamed", &ws.dir).await?;
        delete_branch_name("main/c/renamed", &ws.dir).await?;

        assert_eq!(server.requests().await, [
            REVISION, &sync_from(revision), PATCH_NAME, &sync_from(revision + 1),
            REVISION, REVISION, &delete_request(new), &sync_from(revision + 2),
        ]);
        assert_eq!(branch_names(&mut ws).await?, NAMES);
        Ok(())
    }
}

/// Not signed in to the workspace's server, each call fails before asking it anything.
#[tokio::test]
async fn not_signed_in_is_an_error_and_sends_nothing() -> Result<(), anyhow::Error> {
    let _home = TestHome::install()?;
    let mut ws = TestWorkspace::with_tree(&tree()).await?;
    let main = ws.repo.main;
    let feature = ws.repo.branch("feature", Parent::Branch(main)).await?;
    let server = BranchServer::start_signed_out(&mut ws).await?;
    let expected = format!("You are not signed in to {}", server.server.address());

    let errors = [
        branch(&Parent::Branch(main), "new", &ws.dir).await.unwrap_err(),
        branch_from_working_parent("new", &ws.dir).await.unwrap_err(),
        rename_branch(&feature, "renamed", &ws.dir).await.unwrap_err(),
        delete_branch(&feature, &ws.dir).await.unwrap_err(),
        rename_branch_name("main/feature", "renamed", &ws.dir).await.unwrap_err(),
        delete_branch_name("main/feature", &ws.dir).await.unwrap_err(),
    ];

    for err in errors {
        assert_eq!(err.to_string(), expected);
    }
    assert!(server.requests().await.is_empty());
    assert_eq!(branch_names(&mut ws).await?, ["main", "main/feature"]);
    Ok(())
}
