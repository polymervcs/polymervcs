pub mod pvcserror;

pub mod auth;
pub mod client;
pub mod db;
pub mod ipc;
pub mod localconfig;
pub mod workspace;

use std::{fs, io, path::PathBuf};

use auth::user::User;
use db::{blobsize::BlobSize, branch::{Branch, BranchId}, datetime::DateTime, file::FileId, repository::{Repository, RepositoryId}, user::UserId, MODELS};
use native_db::{Builder, Database};
use url::Url;
use workspace::{workspace::{Workspace, WorkspaceId}, WORKSPACE_MODELS};

use crate::pvcserror::PVCSError;

pub const ROOT_DIR: &str = ".pvcs/";
pub const DB_PATH: &str = "pvcs.db";
pub const WORKSPACE_DB_PATH: &str = "workspace.db";
pub const AUTH_DB_PATH: &str = "auth.db";

pub const DATABASE_DIR: &str = "dbs/";
pub const BLOBS_DIR: &str = "blobs/";

pub fn open_db<'a>(db_path: &PathBuf) -> Result<Database<'a>, PVCSError> {
    let builder = Builder::new();
    if let Ok(db) = builder.open(&MODELS, db_path) {
        return Ok(db)
    };

    let Some(parent) = db_path.parent() else {
        return Err(PVCSError::IOError(io::Error::new(io::ErrorKind::PermissionDenied, format!("Cannot create directory at {:?}", &db_path))));
    };

    fs::create_dir_all(parent)?;    
    let db = match builder.create(&MODELS, db_path) {
        Ok(db) => db,
        Err(err) => return Err(PVCSError::DBError(err)),
    };

    let now = DateTime(chrono::Utc::now());
    let rw = db.rw_transaction()?;
    rw.insert(Repository {
        repository_id: RepositoryId::default(),
        name: "Repository".to_owned(),
        creation_time: now.clone(),
        blob_size: BlobSize { min: 128, average: 512, max: 2048 },
        last_updated_time: now.clone(),
    })?;
    rw.insert(Branch {
        branch_id: BranchId::default(),
        name: "main".to_owned(),
        creation_time: now,
    })?;
    rw.commit()?;

    Ok(db)
}

pub fn open_workspace<'a>(workspace_path: &PathBuf) -> Result<Database<'a>, PVCSError> {
    let builder = Builder::new();
    match builder.open(&WORKSPACE_MODELS, workspace_path) {
        Ok(db) => Ok(db),
        Err(err) => Err(PVCSError::DBError(err)),
    }
}

pub fn new_workspace<'a>(workspace_path: &PathBuf, user_id: &UserId, repository_url: &Url) -> Result<Database<'a>, PVCSError> {
    let Some(parent) = workspace_path.parent() else {
        return Err(PVCSError::IOError(io::Error::new(io::ErrorKind::PermissionDenied, format!("Cannot create directory at {:?}", &workspace_path))));
    };

    fs::create_dir_all(parent)?;
    let builder = Builder::new();
    let workspace_db = match builder.create(&WORKSPACE_MODELS, workspace_path) {
        Ok(db) => db,
        Err(err) => return Err(PVCSError::DBError(err)),
    };

    let now = DateTime(chrono::Utc::now());
    let rw = workspace_db.rw_transaction()?;
    rw.insert(Workspace {
        workspace_id: WorkspaceId::default(),
        user_id: user_id.clone(),
        name: "Workspace".to_owned(),
        repository_url: repository_url.clone(),
        working_branch_id: BranchId::default(),
        working_parent: None,
        active_merge: None,
        root_file_id: FileId::new(&now),
    })?;
    rw.commit()?;

    Ok(workspace_db)
}