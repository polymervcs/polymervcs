use axum::async_trait;
use axum_typed_multipart::{FieldMetadata, TryFromChunks, TryFromMultipart, TypedMultipartError};
use bytes::{Buf, Bytes, BytesMut};
use chrono::prelude::*;
use futures_util::Stream;
use native_db::{native_db, ToKey};
use native_model::{native_model, Model};
use serde::{Deserialize, Serialize};
use uuid::{NoContext, Timestamp, Uuid};

use crate::db::file::FileId;

#[derive(Serialize, Deserialize, PartialEq, Eq, Hash, Debug, Clone, Copy)]
pub struct AncestriesId(pub Uuid);

impl AncestriesId {
    pub fn new(time: DateTime<Utc>) -> Self {
        let timestamp = Timestamp::from_unix(NoContext, time.timestamp() as u64, time.timestamp_subsec_nanos());
        AncestriesId(Uuid::new_v7(timestamp))
    }
}

impl ToKey for AncestriesId {
    fn to_key(&self) -> native_db::Key {
        (&self.0).to_key()
    }
}

#[async_trait]
impl TryFromChunks for AncestriesId {
    async fn try_from_chunks(
        chunks: impl Stream<Item = Result<Bytes, TypedMultipartError>> + Send + Sync + Unpin,
        metadata: FieldMetadata,
    ) -> Result<Self, TypedMultipartError> {
        let num = Bytes::try_from_chunks(chunks, metadata).await?.get_u128();
        Ok(AncestriesId(Uuid::from_u128(num)))
    }
}

#[derive(Serialize, Deserialize, PartialEq, Eq, Hash, Debug, Clone, TryFromMultipart)]
#[native_model(id = 10, version = 1)]
#[native_db(
    secondary_key(root_full_id)
)]
pub struct Ancestries {
    #[primary_key]
    pub ancestries_id: AncestriesId,
    #[secondary_key]
    pub parent_file_id: Option<FileId>,
    pub root_file_id: FileId,
    pub path: String,
    pub file_id: FileId,                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                                            
}

#[async_trait]
impl TryFromChunks for Ancestries {
    async fn try_from_chunks(
        chunks: impl Stream<Item = Result<Bytes, TypedMultipartError>> + Send + Sync + Unpin,
        metadata: FieldMetadata,
    ) -> Result<Self, TypedMultipartError> {
        let json = String::try_from_chunks(chunks, metadata).await?;
        let ancestries = serde_json::from_str(&json).unwrap();
        Ok(ancestries)
    }
}

impl Ancestries {
    pub fn root_full_id(&self) -> Vec<u8> {
        Ancestries::get_root_full_key(&self.root_file_id, &self.path)        
    }

    pub fn get_secondary_key_parent_win_file_id(&self) -> Uuid {
        match self.parent_file_id {
            Some(parent_win_file_id) => parent_win_file_id.0,
            None => Uuid::from_u128(0u128),
        }        
    } 

    pub fn get_secondary_key_win_file_id(&self) -> Uuid {
        self.file_id.0
    }

    pub fn get_root_full_key(root_win_file_id: &FileId, full_path: &str) -> Vec<u8> {
        let root_bytes = root_win_file_id.0.as_bytes();
        let full_bytes = full_path.as_bytes();
        let mut bytes = BytesMut::with_capacity(root_bytes.len() + full_bytes.len());
        bytes.extend(root_bytes);
        bytes.extend(full_bytes);
        bytes.into()
    }
}