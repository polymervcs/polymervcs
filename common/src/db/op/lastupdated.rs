use chrono::{DateTime, Utc};
use native_db::Database;

use crate::{db::metadata::{Metadata, MetadataId}, vcerror::VCError};

pub fn last_updated(db: &Database) -> Result<DateTime<Utc>, VCError> {
    let Some(metadata) = db.r_transaction()?.get().primary::<Metadata>(MetadataId::default())? else {
        return Err(VCError::DBMetadataError);
    };

    Ok(metadata.last_updated_time)
}