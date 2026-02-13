use axum::body::Bytes;
use axum_typed_multipart::{async_trait, FieldMetadata, TryFromChunks, TypedMultipartError};
use bytes::Buf;
use futures_util::stream::Stream;
use itertools::Itertools;
use native_db::*;
use native_model::{native_model, Model};
use serde::{Deserialize, Serialize};
use transaction::RTransaction;
use uuid::{NoContext, Timestamp, Uuid};

use crate::{db::user::UserId, pvcserror::PVCSError};
use crate::db::datetime::DateTime;

use super::{commit::{Commit, CommitId}, onetomany::{branchcommits::{BranchCommits, BranchCommitsKey}, branchparents::{BranchParents, BranchParentsKey, Parent}}};

#[derive(Serialize, Deserialize, PartialEq, Eq, Hash, Debug, Default, Clone)]
pub struct BranchId(pub Uuid);

impl BranchId {
    pub fn default() -> Self {
        BranchId(Uuid::from_u128(0))
    }

    pub fn new(time: &DateTime) -> Self {
        let timestamp = Timestamp::from_unix(NoContext, time.0.timestamp() as u64, time.0.timestamp_subsec_nanos());
        BranchId(Uuid::new_v7(timestamp))
    }

    pub fn get_parent_commit(&self, r: &RTransaction) -> Result<Option<Commit>, PVCSError> {
        let Some(parent) = BranchParents::get(r, self)? else {
            return Ok(None);
        };
    
        Ok(match parent.parent {
            Parent::Branch(_) => None,
            Parent::Commit(commit_id) => Commit::get(r, &commit_id)?
        })
    }

    pub fn get_full_branch_name<'a>(&self, r:  &RTransaction) -> Result<String, PVCSError> {
        let Some(branch) = r.get().primary::<Branch>(self)? else {
            return Err(PVCSError::FindError("Branch doesn't exist".to_owned()));
        };
    
        let Some(branch_parent) =  BranchParents::get(r, &self)? else {
            return Ok(branch.name.to_owned())
        };
        
        let parent_name = match branch_parent.parent {
            Parent::Branch(branch_id) => branch_id.get_full_branch_name(r)?,
            Parent::Commit(commit_id) => {
                let Some(branch) = Branch::get_from_commit_id(r, &commit_id)? else {
                    return Err(PVCSError::FindError("Commit doesn't exist".to_owned()));
                };
                branch.branch_id.get_full_branch_name(r)?
            },
        };
    
        
        Ok(format!("{}/{}", parent_name, branch.name))
    }

    pub fn get_latest_commit(&self, r: &RTransaction) -> Result<Option<Commit>, PVCSError> {
        Ok(r.scan().secondary::<BranchCommits>(BranchCommitsKey::branch_id)?
            .start_with(self)?
            .filter_map(|bc| bc.ok())
            .filter_map(|bc| r.get().primary::<Commit>(bc.commit_id).ok())
            .filter_map(|c| c)
            .max_by_key(|c| c.creation_time.clone())
        )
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
    pub creation_time: DateTime,
    #[secondary_key]
    pub user_id: UserId,
}

impl Branch {
    pub fn get(r: &RTransaction, branch_id: &BranchId) -> Result<Option<Branch>, PVCSError> { 
        Ok(r.get().primary::<Branch>(branch_id)?)
    }

    pub fn get_all(r: &RTransaction) -> Result<Vec<Branch>, PVCSError> {
        Ok(r.scan().primary::<Branch>()?.all()?.filter_map(|b| b.ok()).collect())
    }

    pub fn get_from_full_branch_name(r: &RTransaction, full_branch_name: &str) -> Result<Option<Branch>, PVCSError> {    
        let (_, branch_name) = full_branch_name.rsplit_once("/").unwrap_or(("", full_branch_name));
        for branch in r.scan().secondary::<Branch>(BranchKey::name)?.start_with(branch_name)?.filter_map(|b| b.ok()) {
            if full_branch_name == branch.branch_id.get_full_branch_name(r)? {
                return Ok(Some(branch));
            }
        }
    
        Ok(None)
    }

    pub fn get_from_commit_id(r: &RTransaction, commit_id: &CommitId) -> Result<Option<Branch>, PVCSError> {   
        let Some(branch_commit) = BranchCommits::get_from_commit_id(r, commit_id)? else {
            return Err(PVCSError::FindError(format!("BranchCommits with \"commit_id\" {} does not exist", commit_id.0.to_string())));
        };
    
        Ok(r.get().primary::<Branch>(branch_commit.branch_id)?)
    }

    pub fn get_parent(r: &RTransaction, branch: &Branch) -> Result<Option<Branch>, PVCSError> {
        let Some(branch_parent) = BranchParents::get(&r, &branch.branch_id)? else {
            return Ok(None);
        };
        
        Ok(match branch_parent.parent {
            Parent::Branch(branch_id) => r.get().primary::<Branch>(&branch_id)?,
            Parent::Commit(commit_id) => Branch::get_from_commit_id(r, &commit_id)?,
        })
    }

    pub fn get_child(r: &RTransaction, parent_branch: &Branch, child_branch_name: &str) -> Result<Option<Branch>, PVCSError> {
        Ok(r.scan().secondary::<BranchParents>(BranchParentsKey::branch_id)?
            .start_with(&parent_branch.branch_id)?
            .filter_map(|bb| r.get().primary::<Branch>(bb.unwrap().branch_id).unwrap())
            .find(|child_branch| child_branch.name == child_branch_name)
        )
    }

    pub fn get_latest_working_parent(r: &RTransaction, branch_id: &BranchId) -> Result<Parent, PVCSError> {
        let branch_commits: Vec<BranchCommits> = r.scan().secondary::<BranchCommits>(BranchCommitsKey::branch_id)?
            .start_with(branch_id)?
            .try_collect()?;

        let mut commits: Vec<Commit> = branch_commits.into_iter()
            .filter_map(|bc| r.get().primary::<Commit>(bc.commit_id).ok())
            .filter_map(|o| o)
            .collect();

        // Get latest commit on branch
        commits.sort_by(|a,b| a.creation_time.0.cmp(&b.creation_time.0));

        let parent = if let Some(commit) = commits.get(0) {
            Parent::Commit(commit.commit_id)
        } else {
            Parent::Branch(branch_id.clone())
        };

        Ok(parent)
    }
}