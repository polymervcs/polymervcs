//! `TestServer`, the real server on a free port of `127.0.0.1`, with its data in a temporary folder, and the client
//! signed in to it as the server's first admin.

use std::{net::{Ipv4Addr, SocketAddr}, path::{Path, PathBuf}};

use anyhow::Context;
use common::{
    auth::validation::{email::Email, password::Password, serverurl::ServerUrl},
    client::{findbranches::find_branches, sessionstore::save_session, signin::signin, workspace::create_workspace},
    db::{branch::BranchId, commit::{Commit, CommitId}, onetomany::branchparents::Parent},
    get_workspace,
    open_workspace_db,
    testing::{TestHome, Tree, TreeEntry, sorted},
    workspace::{activemerge::ActiveMerge, manytomany::pendingfile::PendingFile, op::pending::refresh_pending},
    PVCS_ROOT_DIR,
};
use dioxus::server::axum::{self, middleware};
use path_slash::PathExt;
use tempfile::TempDir;
use tokio::{net::TcpListener, task::JoinHandle};
use url::Url;

use crate::{db::open_server_db, serve::{Services, ip_hosts_only}, serverconfig::serverconfig::ServerConfig};

/// The server's first admin, whom the client signs in as.
pub(crate) const ADMIN_EMAIL: &str = "admin@example.com";
pub(crate) const ADMIN_PASSWORD: &str = "Quartz-Lantern-Orbit-7193";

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
    /// The client's home folder and session store, to set the merge tool in its config.
    pub home: TestHome,
    workspaces_dir: PathBuf,
    serving: JoinHandle<()>,
    _temp_dir: TempDir,
}

impl TestServer {
    /// Starts a server with no data, sets up its first admin and signs the client in as them, keeping the session
    /// where the client keeps sessions. Installs a [`TestHome`] for that, so it's the first thing a test does.
    pub(crate) async fn start() -> Result<Self, anyhow::Error> {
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
        let config = ServerConfig { port, base_url: Url::parse("http://127.0.0.1")?, ..ServerConfig::default() };

        // As `serve::run` builds it, without reading a config from the home folder, and serving HTTP as it does
        // without a certificate.
        ensure_public_dir()?;
        let db = open_server_db(&server_dir).await?;
        let services = Services::new(&config, &server_dir, &db).await?;
        let router = services.router().layer(middleware::from_fn(ip_hosts_only));
        let serving = tokio::spawn(async move {
            axum::serve(listener, router).await.expect("the test server stopped serving");
        });

        let url = ServerUrl::new(&format!("127.0.0.1:{port}"))?;
        let server = Self { url, db, server_dir, home, workspaces_dir, serving, _temp_dir: temp_dir };
        server.init_admin().await?;
        let session = signin(&server.url, &Email { email: ADMIN_EMAIL.to_owned() }, &Password { password: ADMIN_PASSWORD.to_owned() }).await?;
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
        create_workspace(&self.url, &name.to_owned(), &self.workspaces_dir).await
            .with_context(|| format!("Couldn't create the workspace {name}"))?;
        Ok(self.workspaces_dir.join(name))
    }

    /// The server's latest commit on `branch`, from its own database.
    pub(crate) async fn latest_commit(&self, branch: BranchId) -> Result<Option<CommitId>, anyhow::Error> {
        let mut db = self.db.clone();
        Ok(branch.get_latest_commit(&mut db).await?.map(|commit: Commit| commit.commit_id))
    }

    /// The commit `commit_id`, from the server's own database.
    pub(crate) async fn commit(&self, commit_id: CommitId) -> Result<Commit, anyhow::Error> {
        let mut db = self.db.clone();
        Commit::filter_by_commit_id(commit_id).first().exec(&mut db).await?
            .with_context(|| format!("The server has no commit {commit_id:?}"))
    }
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
pub(crate) async fn commit_all(dir: &PathBuf, message: &str) -> Result<CommitId, anyhow::Error> {
    refresh_pending(dir).await?;
    common::client::commit::commit(message, dir).await
}

/// What the workspace at `dir` works from.
pub(crate) async fn working_parent(dir: &PathBuf) -> Result<Parent, anyhow::Error> {
    let mut workspace_db = open_workspace_db(dir).await?;
    Ok(get_workspace(&mut workspace_db).await?.working_parent)
}

/// The merge the workspace at `dir` is in the middle of, if any.
pub(crate) async fn active_merge(dir: &PathBuf) -> Result<Option<ActiveMerge>, anyhow::Error> {
    let mut workspace_db = open_workspace_db(dir).await?;
    Ok(get_workspace(&mut workspace_db).await?.active_merge.0)
}

/// The paths of the workspace's pending changes, sorted, after recording what changed on disk.
pub(crate) async fn pending_paths(dir: &PathBuf) -> Result<Vec<String>, anyhow::Error> {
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
pub(crate) async fn main_branch(dir: &PathBuf) -> Result<BranchId, anyhow::Error> {
    branch_named(dir, "main").await
}

/// The branch named `name` (its own name, not its full name), as the workspace at `dir` has it. Fails unless there's
/// exactly one.
pub(crate) async fn branch_named(dir: &PathBuf, name: &str) -> Result<BranchId, anyhow::Error> {
    let mut branches = find_branches(dir).await?.into_iter().filter(|branch| branch.name == name);
    let branch = branches.next().with_context(|| format!("The workspace has no branch named {name}"))?;
    anyhow::ensure!(branches.next().is_none(), "The workspace has more than one branch named {name}");
    Ok(branch.branch_id)
}
