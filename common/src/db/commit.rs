use axum::body::Bytes;
use axum_typed_multipart::{async_trait, FieldMetadata, TryFromChunks, TypedMultipartError};
use bytes::Buf;
use native_db::{transaction::RTransaction, *};
use native_model::{native_model, Model};
use serde::{Deserialize, Serialize};
use uuid::{NoContext, Timestamp, Uuid};
use futures_util::stream::Stream;

use super::{branch::{Branch, BranchId}, file::FileId, onetomany::{branchcommits::BranchCommits, branchparents::{BranchParents, Parent}}, user::UserId};
use crate::{db::datetime::DateTime, pvcserror::PVCSError};

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone, Copy, PartialOrd, Eq, Ord)]
pub struct CommitId(pub Uuid);

impl CommitId {
    pub fn new(time: &DateTime) -> Self {
        let timestamp = Timestamp::from_unix(NoContext, time.0.timestamp() as u64, time.0.timestamp_subsec_nanos());
        CommitId(Uuid::new_v7(timestamp))
    }

    pub fn get_branch(r: &RTransaction, commit_id: &CommitId) -> Result<Option<Branch>, PVCSError> { 
        let Some(branch_commit) = BranchCommits::get_from_commit_id(r, commit_id)? else {
            return Err(PVCSError::FindError(format!("BranchCommits with \"commit_id\" {} does not exist", commit_id.0.to_string())));
        };
    
        Ok(r.get().primary::<Branch>(branch_commit.branch_id)?)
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

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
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

impl Commit {
    pub fn get(r: &RTransaction, commit_id: &CommitId) -> Result<Option<Commit>, PVCSError> { 
        Ok(r.get().primary::<Commit>(commit_id)?)
    }

    pub fn get_parent_from_branch_id(r: &RTransaction, branch_id: &BranchId) -> Result<Option<Commit>, PVCSError> {
        let Some(parent) = BranchParents::get(r, &branch_id)? else {
            return Ok(None);
        };
    
        Ok(match parent.parent {
            Parent::Branch(_) => None,
            Parent::Commit(commit_id) => Commit::get(r, &commit_id)?
        })
    }
}