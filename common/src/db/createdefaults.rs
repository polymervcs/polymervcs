use chrono::Utc;
use native_db::Database;

use crate::pvcserror::PVCSError;

use super::{blobsize::BlobSize, branch::{Branch, BranchId}, metadata::{Metadata, MetadataId}, onetomany::repositorybranches::{RepositoryBranches, RepositoryBranchesId}, repository::{Repository, RepositoryId}};

pub fn create_defaults(db: &Database) -> Result<(), PVCSError> {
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

    if let None = db.r_transaction()?.get().primary::<Metadata>(MetadataId::default())? {
        let rw = db.rw_transaction()?;
        rw.insert(Metadata {
            metadata_id: MetadataId::default(),
            last_updated_time: now,
        })?;
        rw.commit()?;
    }

    Ok(())
}