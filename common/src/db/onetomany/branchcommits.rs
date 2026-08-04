use serde::{Deserialize, Serialize};
use uuid::{NoContext, Timestamp, Uuid};

use crate::{db::{branch::BranchId, commit::CommitId, datetime::DateTime}, pvcserror::PVCSError};

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone, Copy, toasty::Embed)]
pub struct BranchCommitsId(pub Uuid);

impl BranchCommitsId {
    pub fn new(time: &DateTime) -> Self {
        let timestamp = Timestamp::from_unix(NoContext, time.0.as_second() as u64, time.0.subsec_nanosecond() as u32);
        BranchCommitsId(Uuid::new_v7(timestamp))
    }
}

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone, toasty::Model)]
pub struct BranchCommits {
    #[key]
    pub branch_commits_id: BranchCommitsId,
    #[index]
    pub branch_id: BranchId,
    #[unique]
    pub commit_id: CommitId,
}

impl BranchCommits {
    pub async fn get_from_commit_id(db: &mut dyn toasty::Executor, commit_id: &CommitId) -> Result<Option<BranchCommits>, PVCSError> {
        Ok(BranchCommits::filter_by_commit_id(commit_id).first().exec(db).await?)
    }
}
