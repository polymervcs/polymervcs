use serde::{Deserialize, Serialize};
use uuid::{NoContext, Timestamp, Uuid};

use crate::db::{branch::BranchId, commit::CommitId, user::UserId};

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone, toasty::Embed)]
pub enum LockType {
    Locked,
    Retained,
}

#[derive(Serialize, Deserialize, PartialEq, Eq, Hash, Debug, Clone, Copy, toasty::Embed)]
pub struct LockId(pub Uuid);

impl LockId {
    pub fn new(time: &jiff::Timestamp) -> Self {
        let timestamp = Timestamp::from_unix(NoContext, time.as_second() as u64, time.subsec_nanosecond() as u32);
        LockId(Uuid::new_v7(timestamp))
    }
}

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone, toasty::Model)]
pub struct Lock {
    #[key]
    pub lock_id: LockId,
    #[index]
    pub file_path: String,
    #[index]
    pub destination_branch_id: BranchId,
    #[index]
    pub holder_branch_id: BranchId,
    #[index]
    pub holder_commit_id: Option<CommitId>,
    pub lock_type: LockType,
    #[index]
    pub user_id: UserId,
    pub workspace_name: String,
    pub creation_time: jiff::Timestamp,
    #[index]
    pub revision: u64,
}

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone, toasty::Model)]
pub struct DeletedLock {
    #[key]
    pub lock_id: LockId,
    #[index]
    pub time: jiff::Timestamp,
    #[index]
    pub revision: u64,
}
