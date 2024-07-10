use chrono::prelude::*;
use native_db::{native_db, ToKey};
use native_model::{native_model, Model};
use serde::{Deserialize, Serialize};
use uuid::{NoContext, Timestamp, Uuid};

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
pub struct MetadataId(pub Uuid);

impl MetadataId {
    pub fn default() -> Self {
        MetadataId(Uuid::from_u128(0))
    }
}

impl ToKey for MetadataId {
    fn to_key(&self) -> native_db::Key {
        (&self.0).to_key()
    }
}

impl ToKey for &MetadataId {
    fn to_key(&self) -> native_db::Key {
        (&self.0).to_key()
    }
}

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
#[native_model(id = 0, version = 1)]
#[native_db]
pub struct Metadata {
    #[primary_key]
    pub metadata_id: MetadataId,
    pub last_updated_time: DateTime<Utc>
}