use axum::body::Bytes;
use axum_typed_multipart::{async_trait, FieldMetadata, TryFromChunks, TypedMultipartError};
use bytes::Buf;
use futures_util::stream::Stream;
use native_db::*;
use native_model::{native_model, Model};
use serde::{Deserialize, Serialize};
use transaction::RTransaction;
use uuid::{NoContext, Timestamp, Uuid};

use crate::pvcserror::PVCSError;
use crate::db::datetime::DateTime;

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
pub struct BranchId(pub Uuid);

impl BranchId {
    pub fn default() -> Self {
        BranchId(Uuid::from_u128(0))
    }

    pub fn new(time: &DateTime) -> Self {
        let timestamp = Timestamp::from_unix(NoContext, time.0.timestamp() as u64, time.0.timestamp_subsec_nanos());
        BranchId(Uuid::new_v7(timestamp))
    }
}

impl ToKey for BranchId {
    fn to_key(&self) -> Key {
        Key::new(self.0.as_bytes().to_vec())
    }

    fn key_names() -> Vec<String> {
        vec!["BranchId".to_string()]
    }
}

impl ToKey for &BranchId {
    fn to_key(&self) -> Key {
        Key::new(self.0.as_bytes().to_vec())
    }

    fn key_names() -> Vec<String> {
        vec!["BranchId".to_string()]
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
    #[secondary_key(unique)]
    pub name: String,
    #[secondary_key]
    pub creation_time: DateTime
}

impl Branch {
    pub fn get_all(r: &RTransaction) -> Result<Vec<Branch>, PVCSError> {
        Ok(r.scan().primary::<Branch>()?.all()?.filter_map(|b| b.ok()).collect())
    }
}