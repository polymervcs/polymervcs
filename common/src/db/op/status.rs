use native_db::Database;

use crate::{db::{branch::Branch, manytomany::workingancestries::WorkingAncestries, workspace::{Workspace, WorkspaceId}}, vcerror::VCError};

pub fn status(db: &Database) -> Result<(), VCError> {
    let r = db.r_transaction()?;

    let Some(workspace) = r.get().primary::<Workspace>( WorkspaceId::default())? else {
        return Err(VCError::CommitError("Active workspace does not exist".to_owned()));
    };

    let branch_name = match &workspace.working_branch_id {
        Some(branch_id) => match r.get().primary::<Branch>(&branch_id.0)? {
            Some(branch) => branch.name,
            None => "(none)".to_owned(),
        },
        None => "(none)".to_owned(),
    };

    println!("workspace: {}", workspace.name);
    println!("branch: {}", branch_name);

    let mut files = r.scan().primary::<WorkingAncestries>()?.all().map(|w| w.unwrap().path).collect::<Vec<_>>();
    files.sort();
    for file in files {
        println!("\t{}", file);
    }

    Ok(())
}