use std::path::PathBuf;

use axum::{async_trait, body::Bytes};
use axum_typed_multipart::{FieldMetadata, TryFromChunks, TypedMultipartError};
use bytes::Buf;
use chrono::prelude::*;
use native_db::ToKey;
use serde::{Deserialize, Serialize};
use uuid::{NoContext, Timestamp, Uuid};
use futures_util::stream::Stream;

use crate::pvcserror::PVCSError;

use super::blob::BlobId;

#[derive(Serialize, Deserialize, Eq, PartialEq, Hash, Debug, Clone, Copy)]
pub struct FileId(pub Uuid);

impl FileId {
    pub fn new(time: DateTime<Utc>) -> Self {
        let timestamp = Timestamp::from_unix(NoContext, time.timestamp() as u64, time.timestamp_subsec_nanos());
        FileId(Uuid::new_v7(timestamp))
    }
}

impl ToKey for FileId {
    fn to_key(&self) -> native_db::Key {
        (&self.0).to_key()
    }
}

impl ToKey for &FileId {
    fn to_key(&self) -> native_db::Key {
        (&self.0).to_key()
    }
}

#[async_trait]
impl TryFromChunks for FileId {
    async fn try_from_chunks(
        chunks: impl Stream<Item = Result<Bytes, TypedMultipartError>> + Send + Sync + Unpin,
        metadata: FieldMetadata,
    ) -> Result<Self, TypedMultipartError> {
        let num = Bytes::try_from_chunks(chunks, metadata).await?.get_u128();
        Ok(FileId(Uuid::from_u128(num)))
    }
}

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
pub enum FileEntry {
	File(Vec<BlobId>),
    Directory,
}

pub trait File {
    fn file_id(&self) -> &FileId;
    fn size(&self, blob_path: &PathBuf) -> Result<usize, PVCSError>;
}
