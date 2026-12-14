use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use uuid::{NoContext, Timestamp, Uuid};

use crate::{db::{branch::BranchId, commit::CommitId, user::UserId}, paths::RepoPath};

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
    pub file_path: RepoPath,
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

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
pub struct LockDisplayData {
    pub lock: Lock,
    pub destination_full_branch_name: String,
    pub holder_full_branch_name: String,
}

impl LockDisplayData {
    pub async fn get_all(db: &mut dyn toasty::Executor) -> Result<Vec<LockDisplayData>, anyhow::Error> {
        let mut branch_names = HashMap::new();
        let mut locks = vec![];
        for lock in Lock::all().exec(db).await? {
            let mut full_name = async |branch_id: BranchId| -> Result<String, anyhow::Error> {
                if let Some(name) = branch_names.get(&branch_id) { return Ok(String::clone(name)); }
                let name = branch_id.get_full_branch_name(db).await?;
                branch_names.insert(branch_id, name.clone());
                Ok(name)
            };
            let destination_full_branch_name = full_name(lock.destination_branch_id).await?;
            let holder_full_branch_name = full_name(lock.holder_branch_id).await?;
            locks.push(LockDisplayData { lock, destination_full_branch_name, holder_full_branch_name });
        }
        locks.sort_by(|a, b| a.lock.file_path.cmp(&b.lock.file_path).then_with(|| a.destination_full_branch_name.cmp(&b.destination_full_branch_name)));

        Ok(locks)
    }
}
