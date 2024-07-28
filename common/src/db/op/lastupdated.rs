use chrono::{DateTime, Utc};
use native_db::Database;

use crate::{db::repository::{Repository, RepositoryId}, pvcserror::PVCSError};

pub fn last_updated(db: &Database) -> Result<DateTime<Utc>, PVCSError> {
    let Some(repository) = db.r_transaction()?.get().primary::<Repository>(RepositoryId::default())? else {
        return Err(PVCSError::RepositoryError);
    };

    Ok(repository.last_updated_time)
}