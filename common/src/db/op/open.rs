use std::{fs, io, path::PathBuf};

use chrono::Utc;
use native_db::{Database, DatabaseBuilder};

use crate::{db::{blob::Blob, blobsize::BlobSize, branch::{Branch, BranchId}, commit::Commit, committedfile::CommittedFile, lock::Lock, manytomany::{ancestries::Ancestries, workingancestries::WorkingAncestries}, onetomany::{branchbranches::BranchBranches, branchcommits::BranchCommits, repositorybranches::{RepositoryBranches, RepositoryBranchesId}, repositorylocks::RepositoryLocks}, repository::{Repository, RepositoryId}, workspace::{Workspace, WorkspaceId}}, vcerror::VCError};

use super::reset::reset;

pub fn open<'a>(db_path: &PathBuf, builder: &'a mut DatabaseBuilder) -> Result<Database<'a>, VCError> {
    if !db_path.try_exists()? {
        return Err(VCError::CommitError("A version control repo does not seem to exist at in this directory".to_owned()));
    }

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
        return Ok(db)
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
        Err(err) => return Err(VCError::DBError(err)),
    }
}


fn create_defaults(db: &Database) -> Result<(), VCError> {
    let now = Utc::now();

    if let None = db.r_transaction()?.get().primary::<Repository>(RepositoryId::default().0)? {
        let rw = db.rw_transaction()?;
        rw.insert(Repository {
            repository_id: RepositoryId::default(),
            name: "Repository".to_owned(),
            creation_time: now,
            blob_size: BlobSize { min: 128, average: 512, max: 2048 },
        })?;
        rw.commit()?;
    };

    if let None = db.r_transaction()?.get().primary::<Branch>(BranchId::default().0)? {
        let rw = db.rw_transaction()?;
        rw.insert(Branch {
            branch_id: BranchId::default(),
            name: "main".to_owned(),
            creation_time: now,
        })?;
        rw.commit()?;
    }

    if let None = db.r_transaction()?.get().primary::<RepositoryBranches>(RepositoryBranchesId::default().0)? {
        let rw = db.rw_transaction()?;
        rw.insert(RepositoryBranches {
            repository_branches_id: RepositoryBranchesId::default(),
            repository_id: RepositoryId::default(),
            branch_id: BranchId::default(),
        })?;
        rw.commit()?;
    }

    if let None = db.r_transaction()?.get().primary::<Workspace>(WorkspaceId::default().0)? {
        let rw = db.rw_transaction()?;
        let root_file_id = reset(&rw, now)?;
        rw.insert(Workspace {
            workspace_id: WorkspaceId::default(),
            name: "Workspace".to_owned(),
            repository_id: RepositoryId::default(),
            working_branch_id: Some(BranchId::default()),
            working_commit_id: None,
            merge: None,
            root_file_id,
        })?;
        rw.commit()?;
    };

    Ok(())
}
