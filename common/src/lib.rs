pub mod pvcserror;

pub mod auth;
pub mod client;
pub mod db;
pub mod localconfig;
pub mod workspace;

use std::{fs, path::PathBuf};

use bytes::{BufMut, BytesMut};
use db::{blob::{Blob, BlobId}, branch::Branch, committedfile::CommittedFile, file::FileEntry, onetomany::branchparents::Parent, user::UserId, MODELS};
use native_db::{Builder, Database};
use path_slash::PathBufExt;
use tokio::{fs::create_dir_all, io::AsyncWriteExt};
use tokio_retry::Retry;
use tokio_retry::strategy::FixedInterval;
use url::Url;
use workspace::{workspace::{Workspace, WorkspaceId}, WORKSPACE_MODELS};

use crate::pvcserror::PVCSError;

pub const PVCS_ROOT_DIR: &str = ".pvcs";
pub const DB_PATH: &str = "pvcs.db";
pub const WORKSPACE_DB_PATH: &str = "workspace.db";
pub const WORKSPACE_LOCK_PATH: &str = "WORKSPACE_LOCK";
pub const AUTH_DB_PATH: &str = "auth.db";

pub(crate) const BLOBS_DIR: &str = "blobs";
pub(crate) const DB_DIR: &str = "db";

pub async fn new_workspace<'a>(workspace_dir: &PathBuf, user_id: &UserId, repository_url: &Url) -> Result<Database<'a>, PVCSError> {
    let db = open_db(workspace_dir).await?;    
    let workspace_db = match create_workspace_db(workspace_dir) {
        Ok(workspace_db) => workspace_db,
        Err(err) => return Err(err),
    };

    let db_r = db.r_transaction()?;

    let main_branch = Branch::get(&db_r, "main")?.expect("Main Branch not found");
    let working_parent = main_branch.branch_id.get_latest_commit(&db_r)?.map(|latest_commit| Parent::Commit(latest_commit.commit_id));
    
    let rw = workspace_db.rw_transaction()?;
    rw.insert(Workspace {
        workspace_id: WorkspaceId::default(),
        user_id: user_id.clone(),
        name: "Workspace".to_owned(),
        repository_url: repository_url.clone(),
        working_branch_id: main_branch.branch_id,
        working_parent,
        active_merge: None,
    })?;
    rw.commit()?;

    Ok(workspace_db)
}

pub fn current_dir() -> Result<PathBuf, PVCSError> {
    Ok(PathBuf::from(String::from(std::env::current_dir()?.to_slash_lossy())))
}

pub fn create_db<'a>(workspace_dir: &PathBuf) -> Result<Database<'a>, PVCSError> {
    let db_path = db_path(workspace_dir);
    std::fs::create_dir_all(&db_path.parent().unwrap())?;
    Ok(Builder::new().create(&MODELS, db_path)?)
}

pub fn create_workspace_db<'a>(workspace_dir: &PathBuf) -> Result<Database<'a>, PVCSError> {
    let workspace_db_path = workspace_db_path(workspace_dir);
    std::fs::create_dir_all(&workspace_db_path.parent().unwrap())?;
    Ok(Builder::new().create(&WORKSPACE_MODELS, workspace_db_path)?)
}

pub async fn open_db<'a>(workspace_dir: &PathBuf) -> Result<Database<'a>, PVCSError>{
    let retry =  FixedInterval::new(tokio::time::Duration::from_micros(500)).take(2000); // 1 second max
    Ok(Retry::spawn(retry, async move || {
        Builder::new().open(&MODELS, db_path(workspace_dir))
    }).await?)
}

pub fn snapshot_db<'a>(db: &Database<'a>, snapshot_path: &PathBuf) -> Result<Database<'a>, PVCSError> {
    Ok(db.snapshot(&MODELS, snapshot_path)?)
}

pub async fn open_workspace_db<'a>(workspace_dir: &PathBuf) -> Result<Database<'a>, PVCSError>{
    let retry = FixedInterval::new(tokio::time::Duration::from_micros(500)).take(2000); // 1 second max
    Ok(Retry::spawn(retry, async move || {
        Builder::new().open(&WORKSPACE_MODELS, workspace_db_path(workspace_dir))
    }).await?)
}

pub fn get_workspace<'a>(workspace_db: &Database<'a>) -> Result<Workspace, PVCSError> {
    Ok(workspace_db.r_transaction()?.get().primary::<Workspace>(WorkspaceId::default())?.unwrap())
}

pub fn full_path(workspace_dir: &PathBuf, file_path: &String) -> PathBuf {
    PathBuf::from(String::from(workspace_dir.join(file_path).to_slash_lossy()))
}

pub fn root_dir(workspace_dir: &PathBuf) -> PathBuf {
    PathBuf::from(String::from(workspace_dir.join(PVCS_ROOT_DIR).to_slash_lossy()))
}

pub fn db_path(workspace_dir: &PathBuf) -> PathBuf {
    PathBuf::from(String::from(workspace_dir.join(PVCS_ROOT_DIR).join(DB_DIR).join(DB_PATH).to_slash_lossy()))
}

pub fn workspace_db_path(workspace_dir: &PathBuf) -> PathBuf {
    PathBuf::from(String::from(workspace_dir.join(PVCS_ROOT_DIR).join(WORKSPACE_DB_PATH).to_slash_lossy()))
}

pub fn blobs_dir(workspace_dir: &PathBuf) -> PathBuf {
    PathBuf::from(String::from(workspace_dir.join(PVCS_ROOT_DIR).join(BLOBS_DIR).to_slash_lossy()))
}

pub fn workspace_absolute_path(workspace_dir: &PathBuf, pending_file_path: &String) -> PathBuf {
    PathBuf::from(String::from(workspace_dir.join(pending_file_path).to_slash_lossy()))
}

pub fn workspace_relative_path(workspace_dir: &PathBuf, file_path: &PathBuf) -> PathBuf {
    file_path.as_path().strip_prefix(&workspace_dir).unwrap().to_path_buf()
}

pub fn read(blobs_dir: &PathBuf, blob_id: &BlobId) -> Option<Blob> {
    let blob_path = PathBuf::from(String::from(blobs_dir.join(blob_id.path()).to_slash_lossy()));
    let Ok(bytes) = fs::read(blob_path) else {
        return None;
    };
    
    bincode::deserialize(&bytes).ok()
}

pub fn to_bytes(blob_ids: &Vec<BlobId>, blobs_dir: &PathBuf) -> Result<BytesMut, PVCSError> {
    let mut bytes = BytesMut::new();
    for blob_id in blob_ids {
        let Some(blob) = Blob::read(blob_id, blobs_dir) else {
            return Err(PVCSError::BlobError);
        };
        bytes.put(blob.bytes)
    }
    Ok(bytes)
}

pub async fn write_file_entry(absolute_workspace_file_path: PathBuf, blobs_dir: PathBuf, committed_file: CommittedFile) -> Result<(), PVCSError> {
    Ok(match committed_file.entry {
        FileEntry::File(blob_ids) => write_file_entry_file(absolute_workspace_file_path, blobs_dir, &blob_ids).await?,
        FileEntry::Directory => create_dir_all(absolute_workspace_file_path).await?
    })
}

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