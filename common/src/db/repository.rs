use axum::async_trait;
use axum_typed_multipart::{FieldMetadata, TryFromChunks, TypedMultipartError};
use bytes::{Buf, Bytes};
use futures_util::Stream;
use native_db::*;
use native_model::{native_model, Model};
use serde::{Deserialize, Serialize};
use uuid::Uuid;

use super::blobsize::BlobSize;
use crate::db::datetime::DateTime;

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone, Copy)]
pub struct RepositoryId(pub Uuid);

impl RepositoryId {
    pub fn default() -> Self {
        RepositoryId(Uuid::from_u128(0))
    }
}

impl ToKey for RepositoryId {
    fn to_key(&self) -> Key {
        Key::new(self.0.as_bytes().to_vec())
    }

    fn key_names() -> Vec<String> {
        vec!["RepositoryId".to_string()]
    }
}

impl ToKey for &RepositoryId {
    fn to_key(&self) -> Key {
        Key::new(self.0.as_bytes().to_vec())
    }

    fn key_names() -> Vec<String> {
        vec!["RepositoryId".to_string()]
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
    pub creation_time: DateTime,
    pub blob_size: BlobSize,
    pub last_updated_time: DateTime
}
