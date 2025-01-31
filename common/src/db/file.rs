use std::path::PathBuf;

use axum::{async_trait, body::Bytes};
use axum_typed_multipart::{FieldMetadata, TryFromChunks, TypedMultipartError};
use bytes::Buf;
use native_db::*;
use serde::{Deserialize, Serialize};
use uuid::{NoContext, Timestamp, Uuid};
use futures_util::stream::Stream;

use crate::{db::datetime::DateTime,pvcserror::PVCSError};

use super::blob::BlobId;

#[derive(Serialize, Deserialize, Eq, PartialEq, Hash, Debug, Clone, Copy)]
pub struct FileId(pub Uuid);

impl FileId {
    pub fn new(time: &DateTime) -> Self {
        let timestamp = Timestamp::from_unix(NoContext, time.0.timestamp() as u64, time.0.timestamp_subsec_nanos());
        FileId(Uuid::new_v7(timestamp))
    }
}

impl ToKey for FileId {
    fn to_key(&self) -> Key {
        Key::new(self.0.as_bytes().to_vec())
    }

    fn key_names() -> Vec<String> {
        vec!["FileId".to_string()]
    }
}

impl ToKey for &FileId {
    fn to_key(&self) -> Key {
        Key::new(self.0.as_bytes().to_vec())
    }

    fn key_names() -> Vec<String> {
        vec!["FileId".to_string()]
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
