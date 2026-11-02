use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::blobsize::BlobSize;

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
    // Every write to the synced tables bumps this and stamps its rows with the result, so a client
    // can ask for what changed since the revision it last saw.
    pub revision: u64,
    // The highest revision of a tombstone that has been pruned. A client behind this can't be told
    // about everything deleted since its last sync, so it gets a full resync.
    pub pruned_revision: u64,
}
