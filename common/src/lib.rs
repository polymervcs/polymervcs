pub mod pvcserror;

pub mod auth;
pub mod client;
pub mod db;
pub mod localconfig;
pub mod workspace;

use std::path::PathBuf;

use db::{blob::{Blob, BlobId}, branch::Branch, committedfile::CommittedFile, file::FileEntry, onetomany::branchparents::Parent, user::UserId, MODELS};
use native_db::{Builder, Database, transaction::{RTransaction, RwTransaction}};
use path_slash::PathBufExt;
use tokio::{fs::{self, create_dir_all, remove_dir_all, remove_file}, io::AsyncWriteExt};
use url::Url;
use workspace::{workspace::{Workspace, WorkspaceId}, WORKSPACE_MODELS};

use crate::{db::commit::{Commit, CommitId}, pvcserror::PVCSError};

pub const PVCS_ROOT_DIR: &str = ".pvcs";
pub const DB_PATH: &str = "pvcs.db";
pub const WORKSPACE_DB_PATH: &str = "workspace.db";
pub const WORKSPACE_LOCK_PATH: &str = "WORKSPACE_LOCK";
pub const AUTH_DB_PATH: &str = "auth.db";

pub(crate) const BLOBS_DIR: &str = "blobs";
pub(crate) const DB_DIR: &str = "db";

pub async fn new_workspace<'a>(workspace_dir: &PathBuf, user_id: &UserId, repository_url: &Url) -> Result<Database<'a>, PVCSError> {
    let db = open_db(workspace_dir)?;
    let workspace_db = match create_workspace_db(workspace_dir) {
        Ok(workspace_db) => workspace_db,
        Err(err) => return Err(err),
    };

    let db_r = db.r_transaction()?;

    let main_branch = Branch::get_from_full_branch_name(&db_r, "main")?.expect("Main Branch not found");
    let working_parent = main_branch.branch_id
        .get_latest_commit(&db_r)?
        .and_then(|c| Some(Parent::Commit(c.commit_id)))
        .unwrap_or(Parent::Branch(main_branch.branch_id));

    let rw = workspace_db.rw_transaction()?;
    rw.insert(Workspace {
        workspace_id: WorkspaceId::default(),
        user_id: user_id.clone(),
        name: "Workspace".to_owned(),
        repository_url: repository_url.clone(),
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

pub fn open_db<'a>(workspace_dir: &PathBuf) -> Result<Database<'a>, PVCSError>{
    Ok(Builder::new().open(&MODELS, db_path(workspace_dir))?)
}

pub fn snapshot_db<'a>(db: &Database<'a>, snapshot_path: &PathBuf) -> Result<Database<'a>, PVCSError> {
    Ok(db.snapshot(&MODELS, snapshot_path)?)
}

pub fn open_workspace_db<'a>(workspace_dir: &PathBuf) -> Result<Database<'a>, PVCSError>{
    Ok(Builder::new().open(&WORKSPACE_MODELS, workspace_db_path(workspace_dir))?)
}

pub fn get_workspace_from_rw(workspace_db_rw: &RwTransaction) -> Result<Workspace, PVCSError> {
    Ok(workspace_db_rw.get().primary::<Workspace>(WorkspaceId::default())?.unwrap())
}

pub fn get_working_parent_branch_and_commit(db_r: &RTransaction, working_parent: &Parent) -> Result<((Branch, String), Option<Commit>), PVCSError> {
    match working_parent {
        Parent::Branch(branch_id) => {
            let branch = db_r.get().primary::<Branch>(branch_id)?.expect(&format!("Branch {:?} not found", branch_id));
            let full_branch_name = branch.branch_id.get_full_branch_name(&db_r)?;
            Ok(((branch, full_branch_name), None))
        },
        Parent::Commit(commit_id) => {
            let commit = Commit::get(&db_r, commit_id)?.expect("Commit not found");
            let branch = CommitId::get_branch(&db_r, commit_id)?.expect("Branch not found");
            let full_branch_name = branch.branch_id.get_full_branch_name(&db_r)?;
            Ok(((branch, full_branch_name), Some(commit)))
        },
    }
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

pub async fn write_file_entry(absolute_workspace_file_path: PathBuf, blobs_dir: PathBuf, file_entry: FileEntry) -> Result<(), PVCSError> {
    Ok(match file_entry {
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

pub async fn delete_file_entry(absolute_workspace_file_path: PathBuf) -> Result<(), PVCSError> {
    Ok(if absolute_workspace_file_path.is_dir() {
        tokio::fs::remove_dir_all(absolute_workspace_file_path).await?
    } else {
        tokio::fs::remove_file(absolute_workspace_file_path).await?
    })
}
