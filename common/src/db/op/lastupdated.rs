use std::path::PathBuf;

use chrono::{DateTime, Utc};
use std::fs::metadata;

use crate::vcerror::VCError;

pub fn last_updated(db_path: &PathBuf) -> Result<DateTime<Utc>, VCError> {
    let metadata = metadata(db_path)?;
    Ok(DateTime::from(metadata.modified()?))
}