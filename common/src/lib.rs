pub mod auth;
#[cfg(feature = "non-wasm")]
pub mod client;
pub mod clientargs;
pub mod db;
#[cfg(feature = "non-wasm")]
pub mod localconfig;
#[cfg(any(test, feature = "test-util"))]
#[path = "../../test/common/support/mod.rs"]
pub mod testing;
pub mod validation;
#[cfg(feature = "non-wasm")]
pub mod workspace;

#[cfg(feature = "non-wasm")]
use std::path::{Path, PathBuf};
use std::time::Duration;

#[cfg(feature = "non-wasm")]
use db::{blob::{Blob, BlobId}, branch::{Branch, DeletedBranch}, commit::{Commit, DeletedCommit}, file::FileEntry, onetomany::branchparents::Parent, user::UserId};
#[cfg(feature = "non-wasm")]
use path_slash::PathBufExt;
#[cfg(feature = "server")]
use rand::distr::{Alphanumeric, SampleString};
#[cfg(feature = "non-wasm")]
use semver::Version;
#[cfg(feature = "non-wasm")]
use tokio::{fs::create_dir_all, io::AsyncWriteExt};
#[cfg(feature = "non-wasm")]
use toasty_driver_turso::Turso;
#[cfg(feature = "non-wasm")]
use workspace::{ignore::Ignore, workspace::{Workspace, WorkspaceId}};

#[cfg(feature = "non-wasm")]
use crate::{auth::validation::serverurl::ServerUrl, db::{commit::CommitId, commitchange::CommitChange, committedfile::CommittedFile, lock::{DeletedLock, Lock}, lockrule::LockRule, manytomany::{ancestry::Ancestry, lockruledestinations::LockRuleDestinations}, onetomany::{branchcommits::BranchCommits, branchparents::BranchParents}, filepath::FilePath, repository::Repository}, workspace::manytomany::pendingfile::PendingFile};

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
        FilePath,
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

    let main_branch = Branch::get_from_full_branch_name(&mut db, "main").await?.expect("Main Branch not found");
    let working_parent = main_branch.branch_id
        .get_latest_commit(&mut db).await?.map(|c| Parent::Commit(c.commit_id))
        .unwrap_or(Parent::Branch(main_branch.branch_id));

    toasty::create!(Workspace {
        workspace_id: WorkspaceId::default(),
        active_merge: None,
        user_id: *user_id,
        name: "Workspace",
        server_url: server_url.clone(),
        working_parent,
    }).exec(&mut workspace_db).await?;

    Ok(workspace_db)
}

#[cfg(feature = "non-wasm")]
pub fn current_dir() -> Result<PathBuf, anyhow::Error> {
    Ok(PathBuf::from(String::from(std::env::current_dir()?.to_slash_lossy())))
}

#[cfg(feature = "non-wasm")]
pub async fn create_workspace_db(workspace_dir: &Path) -> Result<toasty::Db, anyhow::Error> {
    let workspace_db_path = workspace_db_path(workspace_dir);
    std::fs::create_dir_all(workspace_db_path.parent().unwrap())?;
    let workspace_db = toasty::Db::builder()
        .models(workspace_models())
        .build(Turso::file(&workspace_db_path))
        .await?;
    let _ = workspace_db.push_schema().await;
    Ok(workspace_db)
}

#[cfg(feature = "non-wasm")]
pub async fn open_db(workspace_dir: &Path) -> Result<toasty::Db, anyhow::Error> {
    Ok(toasty::Db::builder()
        .models(db_models())
        .build(Turso::file(db_path(workspace_dir)))
        .await?)
}

#[cfg(feature = "non-wasm")]
// Toasty has no native "export a consistent snapshot" API for the turso/sqlite
// backend, so this copies the underlying database file directly.
pub async fn snapshot_db(workspace_dir: &Path, snapshot_path: &PathBuf) -> Result<(), anyhow::Error> {
    tokio::fs::copy(db_path(workspace_dir), snapshot_path).await?;
    Ok(())
}

#[cfg(feature = "non-wasm")]
pub async fn open_workspace_db(workspace_dir: &PathBuf) -> Result<toasty::Db, anyhow::Error>{
    let workspace_db = toasty::Db::builder()
        .models(workspace_models())
        .build(Turso::file(workspace_db_path(workspace_dir)))
        .await?;
    // Also hides workspaces made before it was hidden, or copied without its hidden attribute
    hide_root_dir(workspace_dir);
    Ok(workspace_db)
}

#[cfg(feature = "non-wasm")]
pub async fn get_workspace(workspace_db: &mut dyn toasty::Executor) -> Result<Workspace, anyhow::Error> {
    Ok(Workspace::get_by_workspace_id(workspace_db, &WorkspaceId::default()).await?)
}

#[cfg(feature = "non-wasm")]
pub async fn workspace_server_url(workspace_dir: &PathBuf) -> Result<ServerUrl, anyhow::Error> {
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

#[cfg(feature = "non-wasm")]
pub fn full_path(workspace_dir: &Path, file_path: &String) -> PathBuf {
    PathBuf::from(String::from(workspace_dir.join(file_path).to_slash_lossy()))
}

#[cfg(feature = "non-wasm")]
pub fn root_dir(workspace_dir: &Path) -> PathBuf {
    PathBuf::from(String::from(workspace_dir.join(PVCS_ROOT_DIR).to_slash_lossy()))
}

// Its leading dot hides it on Linux and macOS, but Windows goes by the hidden attribute. Failing to set it, like on
// a drive that doesn't support it, leaves the workspace working.
#[cfg(all(feature = "non-wasm", windows))]
pub fn hide_root_dir(workspace_dir: &PathBuf) {
    let root_dir = root_dir(workspace_dir);
    let hidden = hf::is_hidden(&root_dir).and_then(|hidden| match hidden {
        true => Ok(()),
        false => hf::hide(&root_dir),
    });
    if let Err(err) = hidden {
        dioxus::prelude::warn!("Couldn't hide {}: {err}", root_dir.display());
    }
}

#[cfg(all(feature = "non-wasm", not(windows)))]
pub fn hide_root_dir(_workspace_dir: &PathBuf) {}

#[cfg(feature = "non-wasm")]
pub fn db_path(workspace_dir: &Path) -> PathBuf {
    PathBuf::from(String::from(workspace_dir.join(PVCS_ROOT_DIR).join(DB_DIR).join(DB_PATH).to_slash_lossy()))
}

#[cfg(feature = "non-wasm")]
pub fn db_dir(workspace_dir: &Path) -> PathBuf {
    PathBuf::from(String::from(workspace_dir.join(PVCS_ROOT_DIR).join(DB_DIR).to_slash_lossy()))
}

#[cfg(feature = "non-wasm")]
pub fn workspace_db_path(workspace_dir: &Path) -> PathBuf {
    PathBuf::from(String::from(workspace_dir.join(PVCS_ROOT_DIR).join(WORKSPACE_DB_PATH).to_slash_lossy()))
}

#[cfg(feature = "non-wasm")]
pub fn workspace_exists(workspace_dir: &Path) -> bool {
    workspace_db_path(workspace_dir).try_exists().unwrap_or(false)
}

#[cfg(feature = "non-wasm")]
pub fn blobs_dir(workspace_dir: &Path) -> PathBuf {
    PathBuf::from(String::from(workspace_dir.join(PVCS_ROOT_DIR).join(BLOBS_DIR).to_slash_lossy()))
}

// rustls is built with aws-lc-rs only, and reqwest panics when it builds a client before a provider is installed.
// aws-lc-rs offers the X25519MLKEM768 post-quantum hybrid key exchange, preferred over classical X25519 by rustls'
// prefer-post-quantum feature. Called first thing in every binary.
#[cfg(feature = "non-wasm")]
pub fn install_crypto_provider() {
    let _ = rustls::crypto::aws_lc_rs::default_provider().install_default();
}

#[cfg(feature = "server")]
pub fn server_dir() -> PathBuf {
    let home_dir = dirs::home_dir().expect("Failed to find the home folder for the server's data");
    PathBuf::from(String::from(home_dir.join(PVCS_SERVER_DIR).to_slash_lossy()))
}

#[cfg(feature = "server")]
pub fn server_db_dir(server_dir: &Path) -> PathBuf {
    PathBuf::from(String::from(server_dir.join(DB_DIR).to_slash_lossy()))
}

#[cfg(feature = "server")]
pub fn server_db_path(server_dir: &Path) -> PathBuf {
    PathBuf::from(String::from(server_dir.join(DB_DIR).join(DB_PATH).to_slash_lossy()))
}

#[cfg(feature = "server")]
pub fn server_blobs_dir(server_dir: &Path) -> PathBuf {
    PathBuf::from(String::from(server_dir.join(BLOBS_DIR).to_slash_lossy()))
}

#[cfg(feature = "server")]
pub fn server_auth_dir(server_dir: &Path) -> PathBuf {
    PathBuf::from(String::from(server_dir.join(AUTH_DIR).to_slash_lossy()))
}

#[cfg(feature = "server")]
pub fn server_auth_db_path(server_dir: &Path) -> PathBuf {
    PathBuf::from(String::from(server_dir.join(AUTH_DIR).join(AUTH_DB_PATH).to_slash_lossy()))
}

#[cfg(feature = "server")]
pub fn server_auth_secret_path(server_dir: &Path) -> PathBuf {
    PathBuf::from(String::from(server_dir.join(AUTH_DIR).join(AUTH_SECRET_PATH).to_slash_lossy()))
}

#[cfg(feature = "non-wasm")]
pub fn workspace_absolute_path(workspace_dir: &Path, pending_file_path: &String) -> PathBuf {
    PathBuf::from(String::from(workspace_dir.join(pending_file_path).to_slash_lossy()))
}

#[cfg(feature = "non-wasm")]
// A path that isn't under the workspace folder, or leaves it with `..`, is an error. A file watcher can report one:
// macOS reports paths with symbolic links resolved, so under another path than the workspace folder's if it was opened
// through a link.
pub fn workspace_relative_path(workspace_dir: &PathBuf, file_path: &Path) -> Result<PathBuf, anyhow::Error> {
    match file_path.strip_prefix(workspace_dir) {
        Ok(relative_path) if relative_path.components().all(|component| matches!(component, std::path::Component::Normal(_))) => Ok(relative_path.to_path_buf()),
        _ => Err(anyhow::anyhow!("{} isn't in the workspace {}", file_path.display(), workspace_dir.display())),
    }
}

#[cfg(feature = "non-wasm")]
pub async fn write_file_entry(absolute_workspace_file_path: PathBuf, blobs_dir: PathBuf, file_entry: FileEntry) -> Result<(), anyhow::Error> {
    match file_entry {
        FileEntry::File(blob_ids) => write_file_entry_file(absolute_workspace_file_path, blobs_dir, &blob_ids).await?,
        FileEntry::Directory => create_dir_all(absolute_workspace_file_path).await?,
    }
    Ok(())
}

#[cfg(feature = "non-wasm")]
pub async fn write_file_entry_file(absolute_workspace_file_path: PathBuf, blobs_dir: PathBuf, blob_ids: &Vec<BlobId>) -> Result<(), anyhow::Error> {
    // This all could probably be optimized
    tokio::fs::create_dir_all(&absolute_workspace_file_path.parent().unwrap()).await?;
    let mut new_file = tokio::fs::File::create(&absolute_workspace_file_path).await?;
    for blob_id in blob_ids {
        let blob =  Blob::read(blob_id, &blobs_dir).ok_or_else(|| anyhow::anyhow!("Blob {:?} not found", blob_id))?;
        new_file.write_all(&blob.bytes).await?;
    }
    new_file.flush().await?;
    Ok(())
}

#[cfg(feature = "non-wasm")]
pub async fn delete_file_entry(absolute_workspace_file_path: PathBuf) -> Result<(), anyhow::Error> {
    if absolute_workspace_file_path.is_dir() {
        tokio::fs::remove_dir_all(absolute_workspace_file_path).await?;
    } else {
        tokio::fs::remove_file(absolute_workspace_file_path).await?;
    }
    Ok(())
}

// Like delete_file_entry, but a folder keeps the ignored files in it, and the folders they're in.
// Writing something else in their place has to delete them first.
#[cfg(feature = "non-wasm")]
pub fn delete_file_entry_except_ignored(workspace_dir: &Path, ignore: &mut Ignore, path: &str) -> Result<(), anyhow::Error> {
    let absolute_path = workspace_absolute_path(workspace_dir, &path.to_string());
    return match std::fs::symlink_metadata(&absolute_path)?.is_dir() {
        // Everything in an ignored folder that isn't tracked is ignored too
        true if ignore.is_ignored(path, true) => Ok(()),
        true => delete_folder_except_ignored(ignore, &absolute_path, path),
        false => remove_non_folder(&absolute_path),
    };

    fn delete_folder_except_ignored(ignore: &mut Ignore, absolute_path: &std::path::Path, path: &str) -> Result<(), anyhow::Error> {
        for entry in std::fs::read_dir(absolute_path)? {
            let entry = entry?;
            let child_path = format!("{path}/{}", entry.file_name().to_string_lossy());
            let is_dir = entry.file_type()?.is_dir();
            if ignore.matches(&child_path, is_dir) { continue; }
            match is_dir {
                true => delete_folder_except_ignored(ignore, &entry.path(), &child_path)?,
                false => remove_non_folder(&entry.path())?,
            }
        }
        match std::fs::remove_dir(absolute_path) {
            Err(err) if err.kind() == std::io::ErrorKind::DirectoryNotEmpty => Ok(()),
            result => Ok(result?),
        }
    }

    // A file, or a symbolic link, which removing doesn't follow
    fn remove_non_folder(absolute_path: &std::path::Path) -> Result<(), anyhow::Error> {
        match absolute_path.is_dir() {
            true => std::fs::remove_dir_all(absolute_path)?,
            false => std::fs::remove_file(absolute_path)?,
        }
        Ok(())
    }
}

#[cfg(feature = "server")]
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
