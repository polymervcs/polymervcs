use axum::{async_trait, body::Bytes};
use axum_typed_multipart::{FieldMetadata, TryFromChunks, TypedMultipartError};
use bytes::Buf;
use chrono::prelude::*;
use futures_util::stream::Stream;
use native_db::{native_db, transaction::RTransaction, ToKey};
use native_model::{native_model, Model};
use serde::{Deserialize, Serialize};
use uuid::{NoContext, Timestamp, Uuid};

use crate::pvcserror::PVCSError;

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
pub struct BranchId(pub Uuid);

impl BranchId {
    pub fn default() -> Self {
        BranchId(Uuid::from_u128(0))
    }

    pub fn new(time: DateTime<Utc>) -> Self {
        let timestamp = Timestamp::from_unix(NoContext, time.timestamp() as u64, time.timestamp_subsec_nanos());
        BranchId(Uuid::new_v7(timestamp))
    }
}

impl ToKey for BranchId {
    fn to_key(&self) -> native_db::Key {
        (&self.0).to_key()
    }
}

impl ToKey for &BranchId {
    fn to_key(&self) -> native_db::Key {
        (&self.0).to_key()
    }
}

#[async_trait]
impl TryFromChunks for BranchId {
    async fn try_from_chunks(
        chunks: impl Stream<Item = Result<Bytes, TypedMultipartError>> + Send + Sync + Unpin,
        metadata: FieldMetadata,
    ) -> Result<Self, TypedMultipartError> {
        let num = Bytes::try_from_chunks(chunks, metadata).await?.get_u128();
        Ok(BranchId(Uuid::from_u128(num)))
    }
}

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
#[native_model(id = 1000, version = 1)]
#[native_db]
pub struct Branch {
    #[primary_key]
    pub branch_id: BranchId,
    #[secondary_key]
    pub name: String,
    #[secondary_key]
    pub creation_time: DateTime<Utc>
}

impl Branch {
    pub fn get_all(r: &RTransaction) -> Result<Vec<Branch>, PVCSError> {
        Ok(r.scan().primary::<Branch>()?.all().filter_map(|b| b.ok()).collect())
    }
}