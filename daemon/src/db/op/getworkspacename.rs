use common::{db::workspace::{Workspace, WorkspaceId}, vcerror::VCError};
use native_db::Database;

pub fn get_workspace_name(db: &Database) -> Result<String, VCError> {
    let r = db.r_transaction()?;

    let Some(workspace) = r.get().primary::<Workspace>( WorkspaceId::default().0)? else {
        return Err(VCError::CommitError("Active workspace does not exist".to_owned()));
    };

    Ok(workspace.name)    
}