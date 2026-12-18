use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::{blobsize::BlobSize, uuidid::uuid_id};

uuid_id! {
    pub struct RepositoryId(pub Uuid);
}

impl RepositoryId {
    /// The ID of the database's only `Repository` row.
    pub const ONLY: RepositoryId = RepositoryId(Uuid::nil());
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
