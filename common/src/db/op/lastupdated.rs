use chrono::{DateTime, Utc};
use native_db::Database;

use crate::{db::metadata::{Metadata, MetadataId}, pvcserror::PVCSError};

pub fn last_updated(db: &Database) -> Result<DateTime<Utc>, PVCSError> {
    let Some(metadata) = db.r_transaction()?.get().primary::<Metadata>(MetadataId::default())? else {
        return Err(PVCSError::DBMetadataError);
    };

    Ok(metadata.last_updated_time)
}