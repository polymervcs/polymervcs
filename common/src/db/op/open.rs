use std::{fs, io, path::PathBuf};

use native_db::{Database, DatabaseBuilder};

use crate::{db::{blob::Blob, branch::Branch, commit::Commit, committedfile::CommittedFile, lock::Lock, manytomany::{ancestries::Ancestries, workingancestries::WorkingAncestries}, onetomany::{branchbranches::BranchBranches, branchcommits::BranchCommits, repositorybranches::RepositoryBranches, repositorylocks::RepositoryLocks}, repository::Repository, workspace::Workspace}, vcerror::VCError};

use super::createdefaults::create_defaults;

pub fn open<'a>(db_path: &PathBuf, builder: &'a mut DatabaseBuilder) -> Result<Database<'a>, VCError> {
    builder.set_cache_size(256 * 1024 * 1024);
    
    builder.define::<Ancestries>()?;
    builder.define::<WorkingAncestries>()?;

    builder.define::<BranchBranches>()?;
    builder.define::<BranchCommits>()?;
    builder.define::<RepositoryBranches>()?;
    builder.define::<RepositoryLocks>()?;

    builder.define::<Blob>()?;
    builder.define::<Branch>()?;
    builder.define::<Commit>()?;
    builder.define::<CommittedFile>()?;
    builder.define::<Lock>()?;
    builder.define::<Repository>()?;
    builder.define::<Workspace>()?;

    if let Ok(db) = builder.open(db_path) {
        return Ok(db);
    };

    let Some(parent) = db_path.parent() else {
        return Err(VCError::IOError(io::Error::new(io::ErrorKind::PermissionDenied, format!("Cannot create directory at {:?}", &db_path))));
    };

    fs::create_dir_all(parent)?;    
    match builder.create(db_path) {
        Ok(db) => {
            create_defaults(&db)?;
            Ok(db)
        },
        Err(err) => return Err(VCError::DatabaseError(err)),
    }
}
