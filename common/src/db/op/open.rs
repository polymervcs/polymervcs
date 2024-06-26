use std::{fs, io, path::PathBuf};

use chrono::Utc;
use native_db::{Builder, Database, Models};

use crate::{db::{blobsize::BlobSize, branch::{Branch, BranchId}, onetomany::repositorybranches::{RepositoryBranches, RepositoryBranchesId}, repository::{Repository, RepositoryId}, workspace::{Workspace, WorkspaceId}, MODELS}, vcerror::VCError};

use super::reset::reset;

pub fn open<'a>(db_path: &PathBuf, models: &'a Models) -> Result<Database<'a>, VCError> {
    let builder = Builder::new();
    if let Ok(db) = builder.open(&models, db_path) {
        return Ok(db)
    };

    let Some(parent) = db_path.parent() else {
        return Err(VCError::IOError(io::Error::new(io::ErrorKind::PermissionDenied, format!("Cannot create directory at {:?}", &db_path))));
    };

    fs::create_dir_all(parent)?;    
    match builder.create(&MODELS, db_path) {
        Ok(db) => {
            create_defaults(&db)?;
            Ok(db)
        },
        Err(err) => return Err(VCError::DBError(err)),
    }
}


fn create_defaults(db: &Database) -> Result<(), VCError> {
    let now = Utc::now();

    if let None = db.r_transaction()?.get().primary::<Repository>(RepositoryId::default())? {
        let rw = db.rw_transaction()?;
        rw.insert(Repository {
            repository_id: RepositoryId::default(),
            name: "Repository".to_owned(),
            creation_time: now,
            blob_size: BlobSize { min: 128, average: 512, max: 2048 },
        })?;
        rw.commit()?;
    };

    if let None = db.r_transaction()?.get().primary::<Branch>(BranchId::default())? {
        let rw = db.rw_transaction()?;
        rw.insert(Branch {
            branch_id: BranchId::default(),
            name: "main".to_owned(),
            creation_time: now,
        })?;
        rw.commit()?;
    }

    if let None = db.r_transaction()?.get().primary::<RepositoryBranches>(RepositoryBranchesId::default())? {
        let rw = db.rw_transaction()?;
        rw.insert(RepositoryBranches {
            repository_branches_id: RepositoryBranchesId::default(),
            repository_id: RepositoryId::default(),
            branch_id: BranchId::default(),
        })?;
        rw.commit()?;
    }

    if let None = db.r_transaction()?.get().primary::<Workspace>(WorkspaceId::default())? {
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
