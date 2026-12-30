//! `TestServer`, the real server on a free port of `127.0.0.1`, with its data in a temporary folder, and the client
//! signed in to it as the server's first admin.

use std::{net::{Ipv4Addr, SocketAddr}, path::{Path, PathBuf}};

use anyhow::Context;
use common::{
    auth::{
        invite::Invite,
        loginsession::LoginSession,
        permission::PermissionType,
        role::{Role, RoleId},
        validation::{email::Email, password::Password, serverurl::ServerUrl},
    },
    client::{findbranches::find_branches, sessionstore::{load_session, save_session}, signin::signin, workspace::create_workspace},
    db::{branch::{Branch, BranchId}, commit::{Commit, CommitId}, lock::Lock, lockrule::LockRuleId, onetomany::branchparents::Parent, user::UserId},
    get_workspace,
    open_workspace_db,
    testing::{TestHome, Tree, TreeEntry, sorted},
    workspace::{activemerge::ActiveMerge, manytomany::pendingfile::PendingFile, op::pending::refresh_pending},
    PVCS_ROOT_DIR,
};
use dioxus::server::axum::{self, middleware};
use path_slash::PathExt;
use reqwest::{Method, StatusCode};
use serde::de::DeserializeOwned;
use serde_json::json;
use tempfile::TempDir;
use tokio::{net::TcpListener, task::JoinHandle};
use url::Url;

use crate::{db::open_server_db, events::events::Events, serve::{Services, ip_hosts_only}, serverconfig::serverconfig::ServerConfig, serverstate::ServerAuth};

/// The server's first admin, whom the client signs in as.
pub(crate) const ADMIN_EMAIL: &str = "admin@example.com";
pub(crate) const ADMIN_PASSWORD: &str = "Quartz-Lantern-Orbit-7193";
/// The password everyone the admin invites sets.
const INVITED_PASSWORD: &str = "Velvet-Harbor-Comet-4826";

/// Someone other than the admin, with a role the admin gave them, signed in to the server through an address of their own, as
/// sessions are kept per address.
pub(crate) struct OtherUser {
    /// Where they reach the server: `localhost:<port>`, which the client also reaches over HTTP/1.1.
    pub url: ServerUrl,
    pub user_id: UserId,
}

/// The server, serving in a task of the test's runtime until it's dropped, and the client signed in to it. Its folder
/// holds the server's data (`server/`, as `~/.pvcsserver` would) and the workspaces made with
/// [`workspace`](Self::workspace) (`workspaces/`).
pub(crate) struct TestServer {
    /// Where the client reaches the server: `127.0.0.1:<port>`, over HTTP/1.1, as for any server without TLS.
    pub url: ServerUrl,
    /// The server's database, the one its routes use, to check what the server holds.
    pub db: toasty::Db,
    /// The server's data folder, as `server_dir()` would be.
    #[expect(dead_code, reason = "for tests of what the server stores")]
    pub server_dir: PathBuf,
    /// Where the server's operations publish their events: `events.subscribe()` before an operation listens for its own.
    pub events: Events,
    /// What the server checks requests with, for what has no route.
    pub auth: ServerAuth,
    /// The client's home folder and session store, to set the merge tool in its config.
    pub home: TestHome,
    port: u16,
    workspaces_dir: PathBuf,
    serving: JoinHandle<()>,
    _temp_dir: TempDir,
}

impl TestServer {
    /// Starts a server with no data, sets up its first admin and signs the client in as them, keeping the session
    /// where the client keeps sessions. Installs a [`TestHome`] for that, so it's the first thing a test does.
    pub(crate) async fn start() -> Result<Self, anyhow::Error> {
        Self::start_with(|_| ()).await
    }

    /// Starts a server as [`start`](Self::start) does, with the settings `configure` changes.
    pub(crate) async fn start_with(configure: impl FnOnce(&mut ServerConfig)) -> Result<Self, anyhow::Error> {
        let home = TestHome::install()?;
        common::install_crypto_provider();

        let temp_dir = tempfile::tempdir()?;
        let root = PathBuf::from(temp_dir.path().to_slash_lossy().into_owned());
        let server_dir = root.join("server");
        let workspaces_dir = root.join("workspaces");
        std::fs::create_dir_all(&workspaces_dir)?;

        // Bound before the server's built, so its port is known and no other test can take it.
        let listener = TcpListener::bind(SocketAddr::new(Ipv4Addr::LOCALHOST.into(), 0)).await?;
        let port = listener.local_addr()?.port();
        let mut config = ServerConfig { port, base_url: Url::parse("http://127.0.0.1")?, ..ServerConfig::default() };
        configure(&mut config);

        // As `serve::run` builds it, without reading a config from the home folder, and serving HTTP as it does
        // without a certificate.
        ensure_public_dir()?;
        let db = open_server_db(&server_dir).await?;
        let services = Services::new(&config, &server_dir, &db).await?;
        let router = services.router().layer(middleware::from_fn(ip_hosts_only));
        let events = services.events.clone();
        let auth = services.auth.clone();
        let serving = tokio::spawn(async move {
            axum::serve(listener, router).await.expect("the test server stopped serving");
        });

        let url = ServerUrl::try_new(format!("127.0.0.1:{port}"))?;
        let server = Self { url, db, server_dir, events, auth, home, port, workspaces_dir, serving, _temp_dir: temp_dir };
        server.init_admin().await?;
        let session = signin(&server.url, &Email::new(ADMIN_EMAIL)?, &Password::new(ADMIN_PASSWORD)?).await?;
        save_session(&server.url, &session).await?;
        Ok(server)
    }

    /// Sets up the server's first admin, as its web page does when it's first opened. The client has no call for it.
    async fn init_admin(&self) -> Result<(), anyhow::Error> {
        #[derive(serde::Serialize)]
        struct Init<'a> {
            email: &'a str,
            password: &'a str,
        }

        let url = self.url.extend(["api", "v1", "init"])?.extended_server_url;
        let response = reqwest::Client::new().post(&url).json(&Init { email: ADMIN_EMAIL, password: ADMIN_PASSWORD }).send().await?;
        let status = response.status();
        anyhow::ensure!(status.is_success(), "Setting up the admin failed with {status}: {}", response.text().await?);
        Ok(())
    }

    /// Makes a workspace from the server, as a person would, in a new folder named `name`, and gives its folder.
    pub(crate) async fn workspace(&self, name: &str) -> Result<PathBuf, anyhow::Error> {
        self.workspace_at(&self.url, name).await
    }

    /// Makes a workspace as [`workspace`](Self::workspace) does, reaching the server at `url`, so as whoever's signed
    /// in there.
    pub(crate) async fn workspace_at(&self, url: &ServerUrl, name: &str) -> Result<PathBuf, anyhow::Error> {
        create_workspace(url, &name.to_owned(), &self.workspaces_dir).await
            .with_context(|| format!("Couldn't create the workspace {name}"))?;
        Ok(self.workspaces_dir.join(name))
    }

    /// Invites `email` as a developer, as [`add_user`](Self::add_user) does.
    pub(crate) async fn add_developer(&self, email: &str) -> Result<OtherUser, anyhow::Error> {
        self.add_user(email, RoleId::DEVELOPER).await
    }

    /// Invites `email` with the role `role_id`, as the admin, and accepts the invite, as they would from its link,
    /// which the server gives back as it has no mailer. Their session is kept for `localhost:<port>`, so there can be
    /// one such user per server.
    pub(crate) async fn add_user(&self, email: &str, role_id: RoleId) -> Result<OtherUser, anyhow::Error> {
        let invite: Invite = self.call(&self.url, Method::PUT, &["users"], "", Some(json!({ "email": email, "role_id": role_id }))).await?;
        let link = invite.delivery.unsent_link().context("The invite was emailed, though the server has no mailer")?;
        let token = link.rsplit('/').next().context("The invite link has no token")?;

        let url = ServerUrl::try_new(format!("localhost:{}", self.port))?;
        let session: LoginSession = call(&url, None, Method::POST, &["invite", "accept"], "", Some(json!({ "token": token, "password": INVITED_PASSWORD }))).await?;
        save_session(&url, &session).await?;
        Ok(OtherUser { url, user_id: session.user.id })
    }

    /// Makes a role named `name` with only `permissions`, as the admin does on the server's web page.
    pub(crate) async fn add_role(&self, name: &str, permissions: &[PermissionType]) -> Result<RoleId, anyhow::Error> {
        let role: Role = self.call(&self.url, Method::PUT, &["roles", ""], &format!("name={name}"), None).await?;
        let mut query = format!("role_id={}", role.id);
        for (i, permission) in permissions.iter().enumerate() {
            query.push_str(&format!("&permission_types[{i}]={permission:?}"));
        }
        self.call::<serde_json::Value>(&self.url, Method::PATCH, &["roles", ""], &query, None).await?;
        Ok(role.id)
    }

    /// Adds a lock rule locking files matching `pattern` toward `destinations`, as the admin does on the server's web
    /// page.
    pub(crate) async fn add_lock_rule(&self, pattern: &str, destinations: &[BranchId]) -> Result<LockRuleId, anyhow::Error> {
        let body = json!({ "patterns": [pattern], "destinations": destinations, "excluded_branches": Vec::<String>::new() });
        let mut lock_rule_ids: Vec<LockRuleId> = self.call(&self.url, Method::POST, &["lockrules"], "", Some(body)).await?;
        anyhow::ensure!(lock_rule_ids.len() == 1, "Adding one lock rule gave {} IDs", lock_rule_ids.len());
        Ok(lock_rule_ids.remove(0))
    }

    /// Changes the lock rule `lock_rule_id`'s pattern and destinations, as the admin does on the server's web page.
    pub(crate) async fn edit_lock_rule(&self, lock_rule_id: &LockRuleId, pattern: &str, destinations: &[BranchId]) -> Result<(), anyhow::Error> {
        let body = json!({ "lock_rule_id": lock_rule_id, "pattern": pattern, "destinations": destinations, "excluded_branches": Vec::<String>::new() });
        self.call::<serde_json::Value>(&self.url, Method::PATCH, &["lockrules"], "", Some(body)).await?;
        Ok(())
    }

    /// Every lock the server holds, from its own database, by path.
    pub(crate) async fn locks(&self) -> Result<Vec<Lock>, anyhow::Error> {
        let mut db = self.db.clone();
        let mut locks = Lock::all().exec(&mut db).await?;
        locks.sort_by(|a, b| a.file_path.cmp(&b.file_path));
        Ok(locks)
    }

    /// Calls the server's `/api/v1/<path>?<query>` as whoever's session is kept for `url`.
    pub(crate) async fn call<T: DeserializeOwned>(&self, url: &ServerUrl, method: Method, path: &[&str], query: &str, body: Option<serde_json::Value>) -> Result<T, anyhow::Error> {
        let session = load_session(url).await?.with_context(|| format!("No one is signed in at {url:?}"))?;
        call(url, Some(&session.access_token), method, path, query, body).await
    }

    /// Sends `method` to the server's `/api/v1/<path>` with no body, as the admin, as a client other than this one
    /// could, skipping the checks this client makes first, and gives back the status and what the server answered.
    pub(crate) async fn send(&self, method: Method, path: &[&str]) -> Result<(StatusCode, String), anyhow::Error> {
        let session = load_session(&self.url).await?.context("The admin isn't signed in")?;
        send(&self.url, Some(&session.access_token), method, path, "", None).await
    }

    /// Sends `method` to `/api/v1/<path>` with the JSON `body` if there is one, as whoever's session is kept for `url`,
    /// and gives back the status and what the server answered.
    pub(crate) async fn send_json(&self, url: &ServerUrl, method: Method, path: &[&str], body: Option<serde_json::Value>) -> Result<(StatusCode, String), anyhow::Error> {
        self.send_query(url, method, path, "", body).await
    }

    /// Sends `method` as [`send_json`](Self::send_json) does, to `/api/v1/<path>?<query>`.
    pub(crate) async fn send_query(&self, url: &ServerUrl, method: Method, path: &[&str], query: &str, body: Option<serde_json::Value>) -> Result<(StatusCode, String), anyhow::Error> {
        let session = load_session(url).await?.with_context(|| format!("No one is signed in at {url:?}"))?;
        send(url, Some(&session.access_token), method, path, query, body).await
    }

    /// The server's latest commit on `branch`, from its own database.
    pub(crate) async fn latest_commit(&self, branch: BranchId) -> Result<Option<CommitId>, anyhow::Error> {
        let mut db = self.db.clone();
        Ok(branch.get_latest_commit(&mut db).await?.map(|commit: Commit| commit.commit_id))
    }

    /// The commit `commit_id`, from the server's own database.
    pub(crate) async fn commit(&self, commit_id: CommitId) -> Result<Commit, anyhow::Error> {
        self.find_commit(commit_id).await?.with_context(|| format!("The server has no commit {commit_id:?}"))
    }

    /// The commit `commit_id`, from the server's own database, if it has it.
    pub(crate) async fn find_commit(&self, commit_id: CommitId) -> Result<Option<Commit>, anyhow::Error> {
        let mut db = self.db.clone();
        Ok(Commit::filter_by_commit_id(commit_id).first().exec(&mut db).await?)
    }

    /// The full name of every branch the server has, from its own database, sorted.
    pub(crate) async fn branch_names(&self) -> Result<Vec<String>, anyhow::Error> {
        let mut db = self.db.clone();
        let mut names = Vec::new();
        for branch in Branch::all().exec(&mut db).await? {
            names.push(branch.branch_id.get_full_branch_name(&mut db).await?);
        }
        Ok(sorted(names))
    }
}

/// Calls `/api/v1/<path>?<query>` on the server at `url` as [`send`] does, and reads the answer as JSON. A refusal
/// gives the server's reason.
async fn call<T: DeserializeOwned>(url: &ServerUrl, access_token: Option<&str>, method: Method, path: &[&str], query: &str, body: Option<serde_json::Value>) -> Result<T, anyhow::Error> {
    let (status, text) = send(url, access_token, method.clone(), path, query, body).await?;
    anyhow::ensure!(status.is_success(), "{method} {path:?} failed with {status}: {text}");
    serde_json::from_str(&text).with_context(|| format!("{method} {path:?} gave {text:?}"))
}

/// Sends `method` to `/api/v1/<path>?<query>` on the server at `url`, with the JSON `body` if there is one and
/// `access_token` if there is one, and gives back the status and the answer's text.
pub(super) async fn send(url: &ServerUrl, access_token: Option<&str>, method: Method, path: &[&str], query: &str, body: Option<serde_json::Value>) -> Result<(StatusCode, String), anyhow::Error> {
    let mut url = url.extend(["api", "v1"].into_iter().chain(path.iter().copied()))?.extended_server_url;
    if !query.is_empty() {
        url = format!("{url}?{query}");
    }
    let mut request = reqwest::Client::new().request(method, &url);
    if let Some(body) = body {
        request = request.json(&body);
    }
    if let Some(access_token) = access_token {
        request = request.bearer_auth(access_token);
    }
    let response = request.send().await?;
    Ok((response.status(), response.text().await?))
}

/// Makes the folder of static files the router serves, an empty one, if it isn't there. The router won't build
/// without it: it reads `public` beside the executable (unless `DIOXUS_PUBLIC_PATH` names another), where `dx bundle`
/// puts the web client's files, and nothing puts one beside a test binary. Tests running at once may each make it.
fn ensure_public_dir() -> Result<(), anyhow::Error> {
    if std::env::var_os("DIOXUS_PUBLIC_PATH").is_some() {
        return Ok(());
    }
    let exe = std::env::current_exe()?;
    let public = exe.parent().context("The test binary is in no folder")?.join("public");
    std::fs::create_dir_all(&public).with_context(|| format!("Couldn't make {}", public.display()))
}

impl Drop for TestServer {
    fn drop(&mut self) {
        self.serving.abort();
    }
}

/// Writes `tree` into the workspace at `dir`: each folder, and each file with its contents, over whatever's there.
/// Like the fixtures' file helpers, it only changes the disk.
pub(crate) fn write_tree(dir: &Path, tree: &Tree) -> Result<(), anyhow::Error> {
    for (path, entry) in tree.entries() {
        let absolute = dir.join(path);
        match entry {
            TreeEntry::Dir => std::fs::create_dir_all(&absolute)?,
            TreeEntry::File(contents) => {
                if let Some(parent) = absolute.parent() {
                    std::fs::create_dir_all(parent)?;
                }
                std::fs::write(&absolute, contents)?;
            },
        }
    }
    Ok(())
}

/// Records everything that changed on disk in the workspace at `dir` and commits it, as a person committing all their
/// changes would.
pub(crate) async fn commit_all(dir: &Path, message: &str) -> Result<CommitId, anyhow::Error> {
    refresh_pending(dir).await?;
    common::client::commit::commit(message, dir).await
}

/// What the workspace at `dir` works from.
pub(crate) async fn working_parent(dir: &Path) -> Result<Parent, anyhow::Error> {
    let mut workspace_db = open_workspace_db(dir).await?;
    Ok(get_workspace(&mut workspace_db).await?.working_parent)
}

/// The merge the workspace at `dir` is in the middle of, if any.
pub(crate) async fn active_merge(dir: &Path) -> Result<Option<ActiveMerge>, anyhow::Error> {
    let mut workspace_db = open_workspace_db(dir).await?;
    Ok(get_workspace(&mut workspace_db).await?.active_merge.0)
}

/// The paths of the workspace's pending changes, sorted, after recording what changed on disk.
pub(crate) async fn pending_paths(dir: &Path) -> Result<Vec<String>, anyhow::Error> {
    refresh_pending(dir).await?;
    let mut workspace_db = open_workspace_db(dir).await?;
    Ok(sorted(PendingFile::all().exec(&mut workspace_db).await?.into_iter().map(|pending_file| pending_file.path.to_string())))
}

/// Whether the folder `dir`, which holds a workspace, reads names differing only by case as one, as file systems
/// usually do on macOS and Windows.
pub(crate) fn ignores_case(dir: &Path) -> bool {
    dir.join(PVCS_ROOT_DIR.to_uppercase()).exists()
}

/// The `main` branch, as the workspace at `dir` has it.
pub(crate) async fn main_branch(dir: &Path) -> Result<BranchId, anyhow::Error> {
    branch_named(dir, "main").await
}

/// The branch named `name` (its own name, not its full name), as the workspace at `dir` has it. Fails unless there's
/// exactly one.
pub(crate) async fn branch_named(dir: &Path, name: &str) -> Result<BranchId, anyhow::Error> {
    let mut branches = find_branches(dir).await?.into_iter().filter(|branch| branch.name == name);
    let branch = branches.next().with_context(|| format!("The workspace has no branch named {name}"))?;
    anyhow::ensure!(branches.next().is_none(), "The workspace has more than one branch named {name}");
    Ok(branch.branch_id)
}
