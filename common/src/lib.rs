#[cfg(feature = "non-wasm")]
pub mod pvcserror;

#[cfg(feature = "non-wasm")]
pub mod auth;
#[cfg(feature = "non-wasm")]
pub mod client;
#[cfg(feature = "non-wasm")]
pub mod db;
#[cfg(feature = "non-wasm")]
pub mod localconfig;
#[cfg(feature = "non-wasm")]
pub mod workspace;

use std::{path::PathBuf, thread};

#[cfg(feature = "non-wasm")]
use db::{blob::{Blob, BlobId}, branch::Branch, commit::Commit, file::FileEntry, onetomany::branchparents::Parent, user::UserId};
#[cfg(feature = "non-wasm")]
use fake::Rng;
#[cfg(feature = "non-wasm")]
use path_slash::PathBufExt;
#[cfg(feature = "server")]
use rand::distr::{Alphanumeric, SampleString};
#[cfg(feature = "non-wasm")]
use tokio::{fs::create_dir_all, io::AsyncWriteExt};
#[cfg(feature = "non-wasm")]
use toasty_driver_turso::Turso;
use url::Url;
#[cfg(feature = "non-wasm")]
use workspace::workspace::{Workspace, WorkspaceId};

#[cfg(feature = "non-wasm")]
use crate::{db::{commit::CommitId, committedfile::CommittedFile, lock::Lock, manytomany::ancestry::Ancestry, onetomany::{branchcommits::BranchCommits, branchparents::BranchParents}, path::FilePath, repository::Repository, user::User}, pvcserror::PVCSError, workspace::manytomany::pendingfile::PendingFile};

pub const PVCS_ROOT_DIR: &str = ".pvcs";
pub const DB_PATH: &str = "pvcs.db";
pub const WORKSPACE_DB_PATH: &str = "workspace.db";
pub const WORKSPACE_LOCK_PATH: &str = "WORKSPACE_LOCK";
pub const AUTH_DB_PATH: &str = "auth.db";

pub(crate) const BLOBS_DIR: &str = "blobs";
pub(crate) const DB_DIR: &str = "db";

#[cfg(feature = "non-wasm")]
fn db_models() -> toasty::ModelSet {
    toasty::models!(
        Ancestry,
        Branch,
        Commit,
        CommittedFile,
        Lock,
        BranchCommits,
        BranchParents,
        FilePath,
        Repository,
        User,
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
pub async fn new_workspace(workspace_dir: &PathBuf, user_id: &UserId, repository_url: &Url) -> Result<toasty::Db, PVCSError> {
    let mut db = open_db(workspace_dir).await?;
    let mut workspace_db = create_workspace_db(workspace_dir).await?;

    let main_branch = Branch::get_from_full_branch_name(&mut db, "main").await?.expect("Main Branch not found");
    let working_parent = main_branch.branch_id
        .get_latest_commit(&mut db).await?
        .and_then(|c| Some(Parent::Commit(c.commit_id)))
        .unwrap_or(Parent::Branch(main_branch.branch_id));

    toasty::create!(Workspace {
        workspace_id: WorkspaceId::default(),
        user_id: user_id.clone(),
        name: "Workspace",
        repository_url: repository_url.clone(),
        working_parent,
    }).exec(&mut workspace_db).await?;

    Ok(workspace_db)
}

#[cfg(feature = "non-wasm")]
pub fn current_dir() -> Result<PathBuf, PVCSError> {
    Ok(PathBuf::from(String::from(std::env::current_dir()?.to_slash_lossy())))
}

#[cfg(feature = "non-wasm")]
pub async fn create_db(workspace_dir: &PathBuf) -> Result<toasty::Db, PVCSError> {
    let db_path = db_path(workspace_dir);
    let db = toasty::Db::builder()
        .models(db_models())
        .build(Turso::file(&db_path))
        .await?;
    db.push_schema().await?;
    Ok(db)
}

#[cfg(feature = "non-wasm")]
pub async fn create_workspace_db(workspace_dir: &PathBuf) -> Result<toasty::Db, PVCSError> {
    let workspace_db_path = workspace_db_path(workspace_dir);
    std::fs::create_dir_all(&workspace_db_path.parent().unwrap())?;
    let workspace_db = toasty::Db::builder()
        .models(workspace_models())
        .build(Turso::file(&workspace_db_path))
        .await?;
    workspace_db.push_schema().await?;
    Ok(workspace_db)
}

#[cfg(feature = "non-wasm")]
pub async fn open_db(db_dir: &PathBuf) -> Result<toasty::Db, PVCSError> {
    Ok(toasty::Db::builder()
        .models(db_models())
        .build(Turso::file(&db_path(db_dir)))
        .await?)
}

#[cfg(feature = "non-wasm")]
// Toasty has no native "export a consistent snapshot" API for the turso/sqlite
// backend, so this copies the underlying database file directly.
pub async fn snapshot_db(workspace_dir: &PathBuf, snapshot_path: &PathBuf) -> Result<(), PVCSError> {
    tokio::fs::copy(db_path(workspace_dir), snapshot_path).await?;
    Ok(())
}

#[cfg(feature = "non-wasm")]
pub async fn open_workspace_db(workspace_dir: &PathBuf) -> Result<toasty::Db, PVCSError>{
    Ok(toasty::Db::builder()
        .models(workspace_models())
        .build(Turso::file(&workspace_db_path(workspace_dir)))
        .await?)
}

#[cfg(feature = "non-wasm")]
pub async fn get_workspace(workspace_db: &mut dyn toasty::Executor) -> Result<Workspace, PVCSError> {
    Ok(Workspace::get_by_workspace_id(workspace_db, &WorkspaceId::default()).await?)
}

#[cfg(feature = "non-wasm")]
pub async fn get_working_parent_branch_and_commit(db: &mut dyn toasty::Executor, working_parent: &Parent) -> Result<((Branch, String), Option<Commit>), PVCSError> {
    match working_parent {
        Parent::Branch(branch_id) => {
            let branch = Branch::filter_by_branch_id(branch_id).first().exec(db).await?.expect(&format!("Branch {:?} not found", branch_id));
            let full_branch_name = branch.branch_id.get_full_branch_name(db).await?;
            Ok(((branch, full_branch_name), None))
        },
        Parent::Commit(commit_id) => {
            let commit = Commit::filter_by_commit_id(commit_id).first().exec(db).await?.expect("Commit not found");
            let branch = CommitId::get_branch(db, commit_id).await?.expect("Branch not found");
            let full_branch_name = branch.branch_id.get_full_branch_name(db).await?;
            Ok(((branch, full_branch_name), Some(commit)))
        },
    }
}

#[cfg(feature = "non-wasm")]
pub fn full_path(workspace_dir: &PathBuf, file_path: &String) -> PathBuf {
    PathBuf::from(String::from(workspace_dir.join(file_path).to_slash_lossy()))
}

#[cfg(feature = "non-wasm")]
pub fn root_dir(workspace_dir: &PathBuf) -> PathBuf {
    PathBuf::from(String::from(workspace_dir.join(PVCS_ROOT_DIR).to_slash_lossy()))
}

#[cfg(feature = "non-wasm")]
pub fn db_path(db_dir: &PathBuf) -> PathBuf {
    PathBuf::from(String::from(db_dir.join(PVCS_ROOT_DIR).join(DB_DIR).join(DB_PATH).to_slash_lossy()))
}

#[cfg(feature = "non-wasm")]
pub fn workspace_db_path(workspace_dir: &PathBuf) -> PathBuf {
    PathBuf::from(String::from(workspace_dir.join(PVCS_ROOT_DIR).join(WORKSPACE_DB_PATH).to_slash_lossy()))
}

#[cfg(feature = "non-wasm")]
pub fn blobs_dir(workspace_dir: &PathBuf) -> PathBuf {
    PathBuf::from(String::from(workspace_dir.join(PVCS_ROOT_DIR).join(BLOBS_DIR).to_slash_lossy()))
}

#[cfg(feature = "non-wasm")]
pub fn workspace_absolute_path(workspace_dir: &PathBuf, pending_file_path: &String) -> PathBuf {
    PathBuf::from(String::from(workspace_dir.join(pending_file_path).to_slash_lossy()))
}

#[cfg(feature = "non-wasm")]
pub fn workspace_relative_path(workspace_dir: &PathBuf, file_path: &PathBuf) -> PathBuf {
    file_path.as_path().strip_prefix(&workspace_dir).unwrap().to_path_buf()
}

#[cfg(feature = "non-wasm")]
pub async fn write_file_entry(absolute_workspace_file_path: PathBuf, blobs_dir: PathBuf, file_entry: FileEntry) -> Result<(), PVCSError> {
    Ok(match file_entry {
        FileEntry::File(blob_ids) => write_file_entry_file(absolute_workspace_file_path, blobs_dir, &blob_ids).await?,
        FileEntry::Directory => create_dir_all(absolute_workspace_file_path).await?
    })
}

#[cfg(feature = "non-wasm")]
pub async fn write_file_entry_file(absolute_workspace_file_path: PathBuf, blobs_dir: PathBuf, blob_ids: &Vec<BlobId>) -> Result<(), PVCSError> {
    // This all could probably be optimized
    tokio::fs::create_dir_all(&absolute_workspace_file_path.parent().unwrap()).await?;
    let mut new_file = tokio::fs::File::create(&absolute_workspace_file_path).await?;
    for blob_id in blob_ids {
        let blob =  Blob::read(&blob_id, &blobs_dir).ok_or(PVCSError::BlobError)?;
        new_file.write_all(&blob.bytes).await?;
    }
    new_file.flush().await?;
    Ok(())
}

#[cfg(feature = "non-wasm")]
pub async fn delete_file_entry(absolute_workspace_file_path: PathBuf) -> Result<(), PVCSError> {
    Ok(if absolute_workspace_file_path.is_dir() {
        tokio::fs::remove_dir_all(absolute_workspace_file_path).await?
    } else {
        tokio::fs::remove_file(absolute_workspace_file_path).await?
    })
}

#[cfg(feature = "server")]
pub fn random_alphanumeric(len: usize) -> String {
    Alphanumeric.sample_string(&mut rand::rng(), len)
}