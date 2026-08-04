use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::blobsize::BlobSize;
use crate::db::datetime::DateTime;

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone, Copy, toasty::Embed)]
pub struct RepositoryId(pub Uuid);

impl RepositoryId {
    pub fn default() -> Self {
        RepositoryId(Uuid::from_u128(0))
    }
}

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone, toasty::Model)]
pub struct Repository {
    #[key]
    pub repository_id: RepositoryId,
    pub name: String,
    pub commit_count: u64,
    pub blob_size: BlobSize,
    pub last_updated_time: DateTime
}
