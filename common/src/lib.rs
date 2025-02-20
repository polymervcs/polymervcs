pub mod pvcserror;

pub mod auth;
pub mod client;
pub mod db;
pub mod localconfig;
pub mod workspace;

use std::{path::PathBuf, sync::Arc};

use db::{branch::{Branch, BranchKey}, datetime::DateTime, file::FileId, onetomany::branchparents::Parent, user::UserId, MODELS};
use debug_stub_derive::DebugStub;
use native_db::{Builder, Database};
use url::Url;
use workspace::{workspace::{Workspace, WorkspaceId}, WORKSPACE_MODELS};

use crate::pvcserror::PVCSError;

pub const PVCS_ROOT_DIR: &str = ".pvcs/";
pub const DB_PATH: &str = "pvcs.db";
pub const WORKSPACE_DB_PATH: &str = "workspace.db";
pub const AUTH_DB_PATH: &str = "auth.db";

pub(crate) const DATABASE_DIR: &str = "dbs/";
pub(crate) const BLOBS_DIR: &str = "blobs/";

#[derive(DebugStub, Clone)]
pub struct PVCSDB {
    #[debug_stub="DB"]
    pub db: Arc<native_db::Database<'static>>
}

impl PVCSDB {
    pub fn open(path: &PathBuf) -> Self {
        PVCSDB { db: Arc::new(open_db(&db_path(path)).expect("DB not found")) }
    }
}

#[derive(DebugStub, Clone)]
pub struct WorkspaceDB{
    #[debug_stub="WorkspaceDB"]
    pub workspace_db: Arc<native_db::Database<'static>>
}

impl WorkspaceDB {
    pub fn open(path: &PathBuf) -> Self {
        WorkspaceDB { workspace_db: Arc::new(open_workspace_db(&&workspace_db_path(path)).expect("Workspace not found")) }
    }
}

pub fn new_workspace<'a>(db_path: &PathBuf, workspace_db_path: &PathBuf, user_id: &UserId, repository_url: &Url) -> Result<Database<'a>, PVCSError> {
    let db = open_db(db_path)?;    
    let workspace_db = match Builder::new().create(&WORKSPACE_MODELS, workspace_db_path) {
        Ok(workspace_db) => workspace_db,
        Err(err) => return Err(PVCSError::DBError(err)),
    };

    let db_r = db.r_transaction()?;
    let main_branch = db_r.get().secondary::<Branch>(BranchKey::name, "main")?.unwrap();
    let working_parent = db::op::get_latest_commit(&db_r, &main_branch.branch_id)?.map(|latest_commit| Parent::Commit(latest_commit.commit_id));
    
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

pub fn open_db<'a>(db_path: &PathBuf) -> Result<Database<'a>, PVCSError>{
    Ok(Builder::new().open(&MODELS, db_path)?)
}

pub fn create_db<'a>(db_path: &PathBuf) -> Result<Database<'a>, PVCSError> {
    Ok(Builder::new().create(&MODELS, db_path)?)
}

pub fn snapshot_db<'a>(db: &Database<'a>, snapshot_path: &PathBuf) -> Result<Database<'a>, PVCSError> {
    Ok(db.snapshot(&MODELS, snapshot_path)?)
}

pub fn open_workspace_db<'a>(workspace_db_path: &PathBuf) -> Result<Database<'a>, PVCSError>{
    Ok(Builder::new().open(&WORKSPACE_MODELS, workspace_db_path)?)
}

pub fn get_workspace<'a>(workspace_db: &Database<'a>) -> Result<Workspace, PVCSError> {
    Ok(workspace_db.r_transaction()?.get().primary::<Workspace>(WorkspaceId::default())?.unwrap())
}

pub fn db_path(workspace_dir: &PathBuf) -> PathBuf {
    workspace_dir.join(PVCS_ROOT_DIR).join(DATABASE_DIR).join(DB_PATH)
}

pub fn workspace_db_path(workspace_dir: &PathBuf) -> PathBuf {
    workspace_dir.join(PVCS_ROOT_DIR).join(DATABASE_DIR).join(WORKSPACE_DB_PATH)
}

pub fn pvcs_dir(workspace_dir: &PathBuf) -> PathBuf {
    workspace_dir.join(PVCS_ROOT_DIR)
}

pub fn blobs_dir(workspace_dir: &PathBuf) -> PathBuf {
    workspace_dir.join(PVCS_ROOT_DIR).join(BLOBS_DIR)
}

pub fn workspace_relative_path(workspace_dir: &PathBuf, file_path: &PathBuf) -> PathBuf {
    file_path.as_path().strip_prefix(&workspace_dir).unwrap().to_path_buf()
}