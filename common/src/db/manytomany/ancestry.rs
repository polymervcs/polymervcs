use std::{collections::HashMap, ops::Index, path::PathBuf};

use axum::body::HttpBody;
use axum_typed_multipart::{async_trait, FieldMetadata, TryFromChunks, TryFromMultipart, TypedMultipartError};
use bytes::{Buf, Bytes};
use fake::Opt;
use futures_util::Stream;
use native_db::{transaction::RTransaction, *};
use native_model::{native_model, Model};
use serde::{Deserialize, Serialize};
use uuid::{NoContext, Timestamp, Uuid};

use crate::{db::{datetime::DateTime, file::FileId, manytomany::ancestry}, pvcserror::PVCSError};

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
    #[secondary_key(unique)]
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
    pub fn get_from_file_id<'a>(r: &RTransaction<'a>, file_id: &FileId) -> Result<Option<Ancestry>, PVCSError> {
        Ok(r.get().secondary::<Ancestry>(AncestryKey::child_file_id, file_id)?)
    }

    pub fn get_children<'a>(r: &RTransaction<'a>, parent_file_id: &FileId) -> Result<Vec<Ancestry>, PVCSError> {
        Ok(r.scan().secondary::<Ancestry>(AncestryKey::parent_file_id)?
            .start_with(Some(parent_file_id))?
            .filter_map(|x| x.ok())
            .collect()
        )
    }

    pub fn get_at_path<'a>(r: &RTransaction<'a>, root_file_id: &FileId, path: &String) -> Result<Option<Ancestry>, PVCSError> {
        fn get_at_path_inner<'a>(r: &RTransaction<'a>, hierarchy: &mut Vec<PathBuf>, parent_file_id: &FileId) -> Result<Option<Ancestry>, PVCSError> {
            Ok(if let Some(last) = hierarchy.pop() {
                for child in Ancestry::get_children(r, parent_file_id)? {
                    if child.path != last.to_str().unwrap() {
                        continue;
                    }
    
                    return get_at_path_inner(r, hierarchy, &child.child_file_id)
                }
                None
            } else {
                Ancestry::get_from_file_id(r, parent_file_id)?
            })
        }

        let mut hierarchy = vec![];
        {
            let mut path_buf = PathBuf::from(path);
            hierarchy.push(path_buf.clone());
            while path_buf.pop() {
                hierarchy.push(path_buf.clone());
            }
            hierarchy.pop(); // don't include the empty root
        }
        get_at_path_inner(r, &mut hierarchy, root_file_id)
    }
}
