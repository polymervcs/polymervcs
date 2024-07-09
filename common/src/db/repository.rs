use axum::async_trait;
use axum_typed_multipart::{FieldMetadata, TryFromChunks, TypedMultipartError};
use bytes::{Buf, Bytes};
use chrono::prelude::*;
use futures_util::Stream;
use native_db::{native_db, ToKey};
use native_model::{native_model, Model};
use serde::{Deserialize, Serialize};
use uuid::{NoContext, Timestamp, Uuid};

use super::blobsize::BlobSize;

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone, Copy)]
pub struct RepositoryId(pub Uuid);

impl RepositoryId {
    pub fn default() -> Self {
        RepositoryId(Uuid::from_u128(0))
    }

    pub fn new(time: DateTime<Utc>) -> Self {
        let timestamp = Timestamp::from_unix(NoContext, time.timestamp() as u64, time.timestamp_subsec_nanos());
        RepositoryId(Uuid::new_v7(timestamp))
    }
}

impl ToKey for RepositoryId {
    fn to_key(&self) -> native_db::Key {
        (&self.0).to_key()
    }
}

impl ToKey for &RepositoryId {
    fn to_key(&self) -> native_db::Key {
        (&self.0).to_key()
    }
}

#[async_trait]
impl TryFromChunks for RepositoryId {
    async fn try_from_chunks(
        chunks: impl Stream<Item = Result<Bytes, TypedMultipartError>> + Send + Sync + Unpin,
        metadata: FieldMetadata,
    ) -> Result<Self, TypedMultipartError> {
        let num = Bytes::try_from_chunks(chunks, metadata).await?.get_u128();
        Ok(RepositoryId(Uuid::from_u128(num)))
    }
}

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
#[native_model(id = 1004, version = 1)]
#[native_db]
pub struct Repository {
    #[primary_key]
    pub repository_id: RepositoryId,
    #[secondary_key]
    pub name: String,
    pub creation_time: DateTime<Utc>,
    pub blob_size: BlobSize
}
