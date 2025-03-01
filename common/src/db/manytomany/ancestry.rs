use axum_typed_multipart::{async_trait, FieldMetadata, TryFromChunks, TryFromMultipart, TypedMultipartError};
use bytes::{Buf, Bytes};
use fake::Opt;
use futures_util::Stream;
use native_db::{transaction::RTransaction, *};
use native_model::{native_model, Model};
use serde::{Deserialize, Serialize};
use uuid::{NoContext, Timestamp, Uuid};

use crate::{db::{datetime::DateTime, file::FileId}, pvcserror::PVCSError};

#[derive(Serialize, Deserialize, PartialEq, Eq, Hash, Debug, Clone, Copy)]
pub struct AncestryId(pub Uuid);

impl AncestryId {
    pub fn new(time: &DateTime) -> Self {
        let timestamp = Timestamp::from_unix(NoContext, time.0.timestamp() as u64, time.0.timestamp_subsec_nanos());
        AncestryId(Uuid::new_v7(timestamp))
    }
}

impl ToKey for AncestryId {
    fn to_key(&self) -> Key {
        Key::new(self.0.as_bytes().to_vec())
    }

    fn key_names() -> Vec<String> {
        vec!["AncestryId".to_string()]
    }
}

#[async_trait]
impl TryFromChunks for AncestryId {
    async fn try_from_chunks(
        chunks: impl Stream<Item = Result<Bytes, TypedMultipartError>> + Send + Sync + Unpin,
        metadata: FieldMetadata,
    ) -> Result<Self, TypedMultipartError> {
        let num = Bytes::try_from_chunks(chunks, metadata).await?.get_u128();
        Ok(AncestryId(Uuid::from_u128(num)))
    }
}

#[derive(Serialize, Deserialize, PartialEq, Eq, Hash, Debug, Clone, TryFromMultipart)]
#[native_model(id = 10, version = 1)]
#[native_db]
pub struct Ancestry {
    #[primary_key]
    pub ancestry_id: AncestryId,
    #[secondary_key]
    pub parent_file_id: Option<FileId>,
    #[secondary_key]
    pub child_file_id: FileId,
    #[secondary_key]
    pub path: String,
}

#[async_trait]
impl TryFromChunks for Ancestry {
    async fn try_from_chunks(
        chunks: impl Stream<Item = Result<Bytes, TypedMultipartError>> + Send + Sync + Unpin,
        metadata: FieldMetadata,
    ) -> Result<Self, TypedMultipartError> {
        let json = String::try_from_chunks(chunks, metadata).await?;
        let ancestry = serde_json::from_str(&json).unwrap();
        Ok(ancestry)
    }
}

impl Ancestry {
    pub fn get_r<'a>(r: &RTransaction<'a>, parent_file_id: &FileId, path: String) -> Result<Option<Ancestry>, PVCSError>{
        Ok(r.scan().secondary::<Ancestry>(AncestryKey::parent_file_id)?
            .start_with(Some(parent_file_id))?
            .filter_map(|x| x.ok())
            .filter(|x| x.path == path)
            .next()
        )
    }
}
