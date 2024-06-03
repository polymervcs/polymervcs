use std::env;

use native_db::DatabaseBuilder;

use crate::{db::{branch::Branch, manytomany::workingancestries::WorkingAncestries, workspace::{Workspace, WorkspaceId}}, vcerror::VCError};

use super::open::open;

pub fn status() -> Result<(), VCError> {
    let db_path = env::current_dir()?.join("vc.db");
    if !db_path.try_exists()? {
        return Err(VCError::CommitError("A version control repo does not seem to exist at in this directory".to_owned()));
    }

    let mut builder = DatabaseBuilder::new();
    let db = open(&db_path, &mut builder)?;
    let r = db.r_transaction()?;

    let Some(workspace) = r.get().primary::<Workspace>( WorkspaceId::default().0)? else {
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

    let mut files = r.scan().primary::<WorkingAncestries>()?.all().map(|w| w.path).collect::<Vec<_>>();
    files.sort();
    for file in files {
        println!("\t{}", file);
    }

    Ok(())
}