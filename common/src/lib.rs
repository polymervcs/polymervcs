pub mod pvcserror;

pub mod auth;
pub mod client;
pub mod db;
pub mod localconfig;
pub mod workspace;

use std::{fs, io, path::PathBuf};

use db::{blobsize::BlobSize, branch::{Branch, BranchId}, datetime::DateTime, file::FileId, repository::{Repository, RepositoryId}, user::UserId, MODELS};
use native_db::{Builder, Database};
use url::Url;
use workspace::{workspace::{Workspace, WorkspaceId}, WORKSPACE_MODELS};

use crate::pvcserror::PVCSError;

pub const PVCS_ROOT_DIR: &str = ".pvcs/";
pub const DB_PATH: &str = "pvcs.db";
pub const WORKSPACE_DB_PATH: &str = "workspace.db";
pub const AUTH_DB_PATH: &str = "auth.db";

pub const DATABASE_DIR: &str = "dbs/";
pub const BLOBS_DIR: &str = "blobs/";

pub fn new_workspace<'a>(workspace_db_path: &PathBuf, user_id: &UserId, repository_url: &Url) -> Result<Database<'a>, PVCSError> {
    let builder = Builder::new();
    let workspace_db = match builder.create(&WORKSPACE_MODELS, workspace_db_path) {
        Ok(workspace_db) => workspace_db,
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

pub fn open_workspace<'a>(workspace_db_path: &PathBuf) -> Result<(Database<'a>, Workspace), PVCSError>{
    let workspace_db = Builder::new().open(&WORKSPACE_MODELS, workspace_db_path)?;            
    let Some(workspace) = workspace_db.r_transaction()?.get().primary::<Workspace>( WorkspaceId::default())? else {
        return Err(PVCSError::SwitchError("Active workspace does not exist".to_owned()));
    };

    Ok((workspace_db, workspace))    
}