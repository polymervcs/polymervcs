use serde::{Deserialize, Serialize};

use crate::{db::{lock::Lock, repository::RepositoryId}, pvcserror::PVCSError};

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct FindLocksArgs {
    pub repository_id: RepositoryId,
}

pub async fn find_locks(db: &mut dyn toasty::Executor) -> Result<Vec<String>, PVCSError> {
    Ok(Lock::all().exec(db).await?
        .into_iter()
        .map(|l| l.file_path)
        .collect()
    )
}
