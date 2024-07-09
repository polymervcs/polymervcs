use chrono::Utc;
use native_db::Database;

use crate::{db::meta::lastupdated::{LastUpdated, LastUpdatedId}, vcerror::VCError};

pub fn last_updated(db: &Database) -> Result<LastUpdated, VCError> {
    Ok(db.r_transaction()?.get().primary::<LastUpdated>(LastUpdatedId::default())?
        .unwrap_or(LastUpdated { last_updated_time: Utc::now() }))
}