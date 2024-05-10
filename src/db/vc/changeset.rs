use chrono::prelude::*;
use native_db::*;
use native_model::*;
use serde::{Deserialize, Serialize};
use uuid::Uuid;

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
pub struct ChangesetId(pub Uuid);

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
#[native_model(id = 3, version = 1)]
#[native_db(primary_key(get_primary_key))]
pub struct Changeset {
    pub changeset_id: ChangesetId,
    pub creation_time: DateTime<Utc>
}

impl Changeset {
    pub fn get_primary_key(&self) -> u128 {
        self.changeset_id.0.as_u128()
    }
}