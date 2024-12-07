use native_db::Database;
use serde::{Deserialize, Serialize};

use crate::{db::{lock::Lock, repository::RepositoryId}, pvcserror::PVCSError};

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct FindLocksArgs {
    pub repository_id: RepositoryId,
}

pub fn find_locks(db: &Database) -> Result<Vec<String>, PVCSError> {    
    Ok(db.r_transaction()?.scan().primary::<Lock>()?.all()?
        .filter_map(|lock|lock.ok())
        .map(|l| l.file_path)
        .collect()
    )   
}