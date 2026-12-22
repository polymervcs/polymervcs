// A public function whose result is the only reason to call it is #[must_use], so a call that drops it is a warning
// where it's made, in every crate. These two pedantic lints keep it so in common, beside the workspace's lints in the
// root Cargo.toml (a crate taking [workspace.lints] can't add its own there).
#![deny(clippy::must_use_candidate, clippy::return_self_not_must_use)]

pub mod auth;
#[cfg(feature = "non-wasm")]
pub mod client;
pub mod clientargs;
pub mod db;
#[cfg(feature = "non-wasm")]
pub mod localconfig;
#[cfg(feature = "non-wasm")]
pub mod migrations;
pub mod paths;
#[cfg(any(test, feature = "test-util"))]
#[path = "../../test/common/support/mod.rs"]
pub mod testing;
#[cfg(feature = "non-wasm")]
pub mod workspace;

#[cfg(feature = "non-wasm")]
use std::path::Path;
use std::time::Duration;

#[cfg(feature = "non-wasm")]
use db::{branch::{Branch, DeletedBranch}, commit::{Commit, DeletedCommit}, onetomany::branchparents::Parent, user::UserId};
#[cfg(feature = "server")]
use rand::distr::{Alphanumeric, SampleString};
#[cfg(feature = "non-wasm")]
use semver::Version;
#[cfg(feature = "non-wasm")]
use toasty_driver_turso::Turso;
#[cfg(feature = "non-wasm")]
use workspace::workspace::{Workspace, WorkspaceId};

#[cfg(feature = "non-wasm")]
use crate::{auth::validation::serverurl::ServerUrl, db::{commit::CommitId, commitchange::CommitChange, committedfile::CommittedFile, lock::{DeletedLock, Lock}, lockrule::LockRule, manytomany::{ancestry::Ancestry, lockruledestinations::LockRuleDestinations}, onetomany::{branchcommits::BranchCommits, branchparents::BranchParents}, repository::Repository}, migrations::{DB_MIGRATIONS, WORKSPACE_MIGRATIONS, migrate}, paths::{create_workspace_db, db_path, hide_root_dir, workspace_db_path}, workspace::manytomany::pendingfile::PendingFile};

pub const PVCS_ROOT_DIR: &str = ".pvcs";
pub const PVCS_SERVER_DIR: &str = ".pvcs-server";
pub const DB_PATH: &str = "pvcs.db";
pub const WORKSPACE_DB_PATH: &str = "workspace.db";
pub const WORKSPACE_LOCK_PATH: &str = "WORKSPACE_LOCK";

pub const REQUEST_TIMEOUT: Duration = Duration::from_secs(10);
pub const MAX_BLOBS_PER_REQUEST: usize = 1000;
#[cfg(feature = "non-wasm")]
const LATEST_RELEASE_URL: &str = "https://polymervcs.com/api/v1/releases/latest.json";

#[cfg(feature = "non-wasm")]
pub(crate) const BLOBS_DIR: &str = "blobs";
#[cfg(feature = "non-wasm")]
pub(crate) const DB_DIR: &str = "db";
#[cfg(feature = "server")]
pub(crate) const AUTH_DIR: &str = "auth";
#[cfg(feature = "server")]
pub(crate) const AUTH_DB_PATH: &str = "auth.db";
#[cfg(feature = "server")]
pub(crate) const AUTH_SECRET_PATH: &str = "auth.secret";

#[cfg(feature = "non-wasm")]
#[must_use]
pub fn db_models() -> toasty::ModelSet {
    toasty::models!(
        Ancestry,
        Branch,
        Commit,
        CommitChange,
        CommittedFile,
        DeletedBranch,
        DeletedCommit,
        DeletedLock,
        Lock,
        LockRule,
        LockRuleDestinations,
        BranchCommits,
        BranchParents,
        Repository,
    )
}

#[cfg(feature = "non-wasm")]
fn workspace_models() -> toasty::ModelSet {
    toasty::models!(
        Workspace,
        PendingFile,
    )
}

#[cfg(feature = "non-wasm")]
pub async fn new_workspace(workspace_dir: &Path, user_id: &UserId, server_url: &ServerUrl) -> Result<toasty::Db, anyhow::Error> {
    let mut db = open_db(workspace_dir).await?;
    let mut workspace_db = create_workspace_db(workspace_dir).await?;

    // The root branch, the only one with no parent: `main` unless it was renamed
    let mut root_branch = None;
    for branch in Branch::all().exec(&mut db).await? {
        if BranchParents::filter_by_branch_id(branch.branch_id).first().exec(&mut db).await?.is_none() {
            root_branch = Some(branch);
            break;
        }
    }
    let root_branch = root_branch.ok_or_else(|| anyhow::anyhow!("The repository has no root branch"))?;
    let working_parent = root_branch.branch_id
        .get_latest_commit(&mut db).await?.map(|c| Parent::Commit(c.commit_id))
        .unwrap_or(Parent::Branch(root_branch.branch_id));

    toasty::create!(Workspace {
        workspace_id: WorkspaceId::ONLY,
        active_merge: None,
        user_id: *user_id,
        name: "Workspace",
        server_url: server_url.clone(),
        working_parent,
        files_matched_at: jiff::Timestamp::now(),
    }).exec(&mut workspace_db).await?;

    Ok(workspace_db)
}

#[cfg(feature = "non-wasm")]
pub async fn open_db(workspace_dir: &Path) -> Result<toasty::Db, anyhow::Error> {
    let db = toasty::Db::builder()
        .models(db_models())
        .build(Turso::file(db_path(workspace_dir)))
        .await?;
    migrate(&db, &DB_MIGRATIONS).await?;
    Ok(db)
}

#[cfg(feature = "non-wasm")]
pub async fn open_workspace_db(workspace_dir: &Path) -> Result<toasty::Db, anyhow::Error>{
    let workspace_db = toasty::Db::builder()
        .models(workspace_models())
        .build(Turso::file(workspace_db_path(workspace_dir)))
        .await?;
    migrate(&workspace_db, &WORKSPACE_MIGRATIONS).await?;
    // Also hides workspaces made before it was hidden, or copied without its hidden attribute
    hide_root_dir(workspace_dir);
    Ok(workspace_db)
}

#[cfg(feature = "non-wasm")]
pub async fn get_workspace(workspace_db: &mut dyn toasty::Executor) -> Result<Workspace, anyhow::Error> {
    Ok(Workspace::get_by_workspace_id(workspace_db, &WorkspaceId::ONLY).await?)
}

#[cfg(feature = "non-wasm")]
pub async fn workspace_server_url(workspace_dir: &Path) -> Result<ServerUrl, anyhow::Error> {
    let mut workspace_db = open_workspace_db(workspace_dir).await?;
    Ok(get_workspace(&mut workspace_db).await?.server_url)
}

#[cfg(feature = "non-wasm")]
pub async fn get_working_parent_branch_and_commit(db: &mut dyn toasty::Executor, working_parent: &Parent) -> Result<((Branch, String), Option<Commit>), anyhow::Error> {
    match working_parent {
        Parent::Branch(branch_id) => {
            let Some(branch) = Branch::filter_by_branch_id(branch_id).first().exec(db).await? else {
                return Err(anyhow::anyhow!("Branch {:?} not found", branch_id));
            };
            let full_branch_name = branch.branch_id.get_full_branch_name(db).await?;
            Ok(((branch, full_branch_name), None))
        },
        Parent::Commit(commit_id) => {
            let Some(commit) = Commit::filter_by_commit_id(commit_id).first().exec(db).await? else {
                return Err(anyhow::anyhow!("Commit {:?} not found", commit_id));
            };
            let Some(branch) = CommitId::get_branch(db, commit_id).await? else {
                return Err(anyhow::anyhow!("Branch for commit {:?} not found", commit_id));
            };
            let full_branch_name = branch.branch_id.get_full_branch_name(db).await?;
            Ok(((branch, full_branch_name), Some(commit)))
        },
    }
}

// rustls is built with aws-lc-rs only, and reqwest panics when it builds a client before a provider is installed.
// aws-lc-rs offers the X25519MLKEM768 post-quantum hybrid key exchange, preferred over classical X25519 by rustls'
// prefer-post-quantum feature. Called first thing in every binary.
#[cfg(feature = "non-wasm")]
pub fn install_crypto_provider() {
    #[expect(clippy::let_underscore_must_use, reason = "it only fails when a provider is already installed, which is what's wanted")]
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
}

#[cfg(feature = "server")]
#[must_use]
pub fn random_alphanumeric(len: usize) -> String {
    Alphanumeric.sample_string(&mut rand::rng(), len)
}

#[cfg(feature = "non-wasm")]
pub async fn check_for_update() -> Result<Option<Version>, anyhow::Error> {
    let latest = crate::client::transport::client()
        .get(LATEST_RELEASE_URL)
        .timeout(REQUEST_TIMEOUT)
        .send().await?
        .error_for_status()?
        .json::<Version>().await?;
    let current = Version::parse(env!("CARGO_PKG_VERSION"))?;
    Ok((latest > current).then_some(latest))
}
