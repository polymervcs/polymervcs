use native_db::Database;

use crate::{db::branch::Branch, pvcserror::PVCSError, workspace::{manytomany::workingancestries::WorkingAncestries, workspace::{Workspace, WorkspaceId}}};

pub fn status(db: &Database, workspace_db: &Database) -> Result<(), PVCSError> {
    let Some(workspace) = workspace_db.r_transaction()?.get().primary::<Workspace>( WorkspaceId::default())? else {
        return Err(PVCSError::CommitError("Active workspace does not exist".to_owned()));
    };

    let branch_name = match db.r_transaction()?.get().primary::<Branch>(&workspace.working_branch_id)? {
        Some(branch) => branch.name,
        None => "(none)".to_owned(),
    };

    println!("workspace: {}", workspace.name);
    println!("branch: {}", branch_name);

    let mut files = db.r_transaction()?.scan().primary::<WorkingAncestries>()?.all().map(|w| w.unwrap().path).collect::<Vec<_>>();
    files.sort();
    for file in files {
        println!("\t{}", file);
    }

    Ok(())
}