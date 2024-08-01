use axum::{async_trait, body::Bytes};
use axum_typed_multipart::{FieldMetadata, TryFromChunks, TypedMultipartError};
use bytes::Buf;
use chrono::prelude::*;
use native_db::{native_db, ToKey};
use native_model::{native_model, Model};
use serde::{Deserialize, Serialize};
use uuid::{NoContext, Timestamp, Uuid};
use futures_util::stream::Stream;

use super::{file::FileId, user::UserId};

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone, Copy)]
pub struct CommitId(pub Uuid);

impl CommitId {
    pub fn new(time: DateTime<Utc>) -> Self {
        let timestamp = Timestamp::from_unix(NoContext, time.timestamp() as u64, time.timestamp_subsec_nanos());
        CommitId(Uuid::new_v7(timestamp))
    }
}

impl ToKey for CommitId {
    fn to_key(&self) -> native_db::Key {
        (&self.0).to_key()
    }
}

impl ToKey for &CommitId {
    fn to_key(&self) -> native_db::Key {
        (&self.0).to_key()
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
    pub root_file_id: FileId,
    pub message: String,
    pub creation_time: DateTime<Utc>,
    pub user_id: UserId,
}

impl Commit {
    pub fn get_secondary_key_root_win_file_id(&self) -> Uuid {
        self.root_file_id.0
    }

    pub fn get_secondary_key_creation_time(&self) -> String {
        self.creation_time.to_rfc3339()
    }
}