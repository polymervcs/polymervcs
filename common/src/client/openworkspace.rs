use std::path::PathBuf;

use native_db::Builder;

use crate::{pvcserror::PVCSError, workspace::{workspace::{Workspace, WorkspaceId}, WORKSPACE_MODELS}, DATABASE_DIR, PVCS_ROOT_DIR, WORKSPACE_DB_PATH};

pub fn open_workspace(workspace_dir: &PathBuf) -> Result<Workspace, PVCSError> {
    let workspace_db_path = workspace_dir.join(PVCS_ROOT_DIR).join(DATABASE_DIR).join(WORKSPACE_DB_PATH);
    let workspace_db = Builder::new().open(&WORKSPACE_MODELS, workspace_db_path)?;            
    let workspace_r = workspace_db.r_transaction()?;
    
    let Some(workspace) = workspace_r.get().primary::<Workspace>(WorkspaceId::default())? else {
        return Err(PVCSError::CommitError("Active workspace does not exist".to_owned()));
    };

    Ok(workspace)
}