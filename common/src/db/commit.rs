use axum::{async_trait, body::Bytes};
use axum_typed_multipart::{FieldMetadata, TryFromChunks, TypedMultipartError};
use bytes::Buf;
use native_db::*;
use native_model::{native_model, Model};
use serde::{Deserialize, Serialize};
use uuid::{NoContext, Timestamp, Uuid};
use futures_util::stream::Stream;

use super::{file::FileId, user::UserId};
use crate::db::datetime::DateTime;

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone, Copy, PartialOrd, Eq, Ord)]
pub struct CommitId(pub Uuid);

impl CommitId {
    pub fn new(time: &DateTime) -> Self {
        let timestamp = Timestamp::from_unix(NoContext, time.0.timestamp() as u64, time.0.timestamp_subsec_nanos());
        CommitId(Uuid::new_v7(timestamp))
    }
}

impl ToKey for CommitId {
    fn to_key(&self) -> Key {
        Key::new(self.0.as_bytes().to_vec())
    }

    fn key_names() -> Vec<String> {
        vec!["CommitId".to_string()]
    }
}

impl ToKey for &CommitId {
    fn to_key(&self) -> Key {
        Key::new(self.0.as_bytes().to_vec())
    }

    fn key_names() -> Vec<String> {
        vec!["CommitId".to_string()]
    }
}

#[async_trait]
impl TryFromChunks for CommitId {
    async fn try_from_chunks(
        chunks: impl Stream<Item = Result<Bytes, TypedMultipartError>> + Send + Sync + Unpin,
        metadata: FieldMetadata,
    ) -> Result<Self, TypedMultipartError> {
        let num = Bytes::try_from_chunks(chunks, metadata).await?.get_u128();
        Ok(CommitId(Uuid::from_u128(num)))
    }
}

#[derive(Serialize, Deserialize, PartialEq, Debug)]
#[native_model(id = 1001, version = 1)]
#[native_db]
pub struct Commit {
    #[primary_key]
    pub commit_id: CommitId,
    #[secondary_key]
    pub root_file_id: FileId,
    pub message: String,
    #[secondary_key]
    pub creation_time: DateTime,
    pub user_id: UserId,
}