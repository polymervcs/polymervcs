pub mod pvcserror;

pub mod auth;
pub mod client;
pub mod db;
pub mod localconfig;
pub mod workspace;

use std::{fs, sync::Arc};

use bytes::{BufMut, BytesMut};
use db::{blob::{Blob, BlobId}, branch::Branch, committedfile::CommittedFile, file::FileEntry, onetomany::branchparents::Parent, user::UserId, MODELS};
use debug_stub_derive::DebugStub;
use native_db::{Builder, Database};
use relative_path::RelativePathBuf;
use tokio::{fs::create_dir_all, io::AsyncWriteExt};
use url::Url;
use workspace::{workspace::{Workspace, WorkspaceId}, WORKSPACE_MODELS};

use crate::pvcserror::PVCSError;

pub const DB_PATH: &str = "pvcs.db";
pub const WORKSPACE_DB_PATH: &str = "workspace.db";
pub const AUTH_DB_PATH: &str = "auth.db";

#[derive(DebugStub, Clone)]
pub struct PVCSDB {
    #[debug_stub="DB"]
    pub db: Arc<native_db::Database<'static>>,
}

pub fn new_workspace<'a>(db_path: &RelativePathBuf, workspace_db_path: &RelativePathBuf, user_id: &UserId, repository_url: &Url) -> Result<Database<'a>, PVCSError> {
    let db = open_db(db_path)?;    
    let workspace_db = match Builder::new().create(&WORKSPACE_MODELS, workspace_db_path.to_path("")) {
        Ok(workspace_db) => workspace_db,
        Err(err) => return Err(PVCSError::DBError(err)),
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
        pending_comment: String::new(),
    })?;
    rw.commit()?;

    Ok(workspace_db)
}

pub fn create_db<'a>(db_path: &RelativePathBuf) -> Result<Database<'a>, PVCSError> {
    Ok(Builder::new().create(&MODELS, db_path.to_path(""))?)
}

pub fn open_db<'a>(db_path: &RelativePathBuf) -> Result<Database<'a>, PVCSError>{
    Ok(Builder::new().open(&MODELS, db_path.to_path(""))?)
}

pub fn snapshot_db<'a>(db: &Database<'a>, snapshot_path: &RelativePathBuf) -> Result<Database<'a>, PVCSError> {
    Ok(db.snapshot(&MODELS, snapshot_path.to_path("").as_path())?)
}

pub fn open_workspace_db<'a>(workspace_db_path: &RelativePathBuf) -> Result<Database<'a>, PVCSError>{
    Ok(Builder::new().open(&WORKSPACE_MODELS, workspace_db_path.to_path(""))?)
}

pub fn get_workspace<'a>(workspace_db: &Database<'a>) -> Result<Workspace, PVCSError> {
    Ok(workspace_db.r_transaction()?.get().primary::<Workspace>(WorkspaceId::default())?.unwrap())
}

pub fn PVCS_ROOT_DIR() -> RelativePathBuf {
    RelativePathBuf::from(".pvcs")
} 

pub fn DATABASE_DIR() -> RelativePathBuf {
    RelativePathBuf::from("dbs")
} 

pub fn BLOBS_DIR() -> RelativePathBuf {
    RelativePathBuf::from("blobs")
} 

pub fn workspace_db_path(workspace_dir: &RelativePathBuf) -> RelativePathBuf {
    workspace_dir.join(PVCS_ROOT_DIR()).join(DATABASE_DIR()).join(DB_PATH)
}

pub fn workspace_workspace_db_path(workspace_dir: &RelativePathBuf) -> RelativePathBuf {
    workspace_dir.join(PVCS_ROOT_DIR()).join(DATABASE_DIR()).join(WORKSPACE_DB_PATH)
}

pub fn workspace_pvcs_dir(workspace_dir: &RelativePathBuf) -> RelativePathBuf {
    workspace_dir.join(PVCS_ROOT_DIR())
}

pub fn workspace_blobs_dir(workspace_dir: &RelativePathBuf) -> RelativePathBuf {
    workspace_dir.join(PVCS_ROOT_DIR()).join(BLOBS_DIR())
}

pub fn workspace_relative_path(workspace_dir: &RelativePathBuf, file_path: &RelativePathBuf) -> RelativePathBuf {
    file_path.strip_prefix(&workspace_dir).unwrap().to_relative_path_buf()
}

pub fn read(blobs_dir: &RelativePathBuf, blob_id: &BlobId) -> Option<Blob> {
    let blob_path = blobs_dir.join(blob_id.path()).to_path("");
    let Ok(bytes) = fs::read(blob_path) else {
        return None;
    };
    
    bincode::deserialize(&bytes).ok()
}

pub fn to_bytes(blob_ids: &Vec<BlobId>, blobs_dir: &RelativePathBuf) -> Result<BytesMut, PVCSError> {
    let mut bytes = BytesMut::new();
    for blob_id in blob_ids {
        let Some(blob) = Blob::read(blob_id, blobs_dir) else {
            return Err(PVCSError::BlobError);
        };
        bytes.put(blob.bytes)
    }
    Ok(bytes)
}

pub async fn write_file_entry(workspace_dir: RelativePathBuf, file_path: RelativePathBuf, blobs_dir: RelativePathBuf, committed_file: CommittedFile) -> Result<(), PVCSError> {
    Ok(match committed_file.entry {
        FileEntry::File(blob_ids) => write_file_entry_file(workspace_dir, file_path, blobs_dir, &blob_ids).await?,
        FileEntry::Directory => create_dir_all(file_path.to_path("")).await?
    })
}

pub async fn write_file_entry_file(workspace_dir: RelativePathBuf, file_path: RelativePathBuf, blobs_dir: RelativePathBuf, blob_ids: &Vec<BlobId>) -> Result<(), PVCSError> {
    // This all could probably be optimized
    let path = workspace_dir.join(file_path).to_path("");
    
    tokio::fs::create_dir_all(&path.parent().unwrap()).await?;
    let mut new_file = tokio::fs::File::create(&path).await?;
    for blob_id in blob_ids {
        let blob =  Blob::read(&blob_id, &blobs_dir).ok_or(PVCSError::BlobError)?;
        new_file.write_all(&blob.bytes).await?;
    }
    new_file.flush().await?;
    Ok(())
}