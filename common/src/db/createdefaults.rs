use chrono::Utc;
use native_db::Database;

use crate::pvcserror::PVCSError;

use super::{blobsize::BlobSize, branch::{Branch, BranchId}, repository::{Repository, RepositoryId}};

pub fn create_defaults(db: &Database) -> Result<(), PVCSError> {
    let now = Utc::now();

    if let None = db.r_transaction()?.get().primary::<Repository>(RepositoryId::default())? {
        let rw = db.rw_transaction()?;
        rw.insert(Repository {
            repository_id: RepositoryId::default(),
            name: "Repository".to_owned(),
            creation_time: now,
            blob_size: BlobSize { min: 128, average: 512, max: 2048 },
            last_updated_time: now,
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

    Ok(())
}