use chrono::{DateTime, Utc};
use native_db::*;
use native_model::{native_model, Model};
use serde::{Serialize, Deserialize};
use uuid::{NoContext, Timestamp, Uuid};

use crate::db::windows::winfile::WinFileId;

use super::{branch::BranchId, commit::CommitId, repository::RepositoryId};

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
pub struct WorkspaceId(Uuid);

impl WorkspaceId {
    pub fn default() -> Self {
        WorkspaceId(Uuid::from_u128(0u128))
    }

    pub fn new(time: DateTime<Utc>) -> Self {
        let timestamp = Timestamp::from_unix(NoContext, time.timestamp() as u64, time.timestamp_subsec_nanos());
        WorkspaceId(Uuid::new_v7(timestamp))
    }

    pub fn as_key(&self) -> u128 {
        //self.0.as_u128()
        0u128
    }
}

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
#[native_model(id = 6, version = 1)]
#[native_db(
    primary_key(get_primary_key),
    secondary_key(get_secondary_key_name),
)]
pub struct Workspace {
    pub workspace_id: WorkspaceId,
    pub name: String,
    pub repository_id: RepositoryId,
    pub active_branch_id: Option<BranchId>,
    pub win_file_root_id: WinFileId,
    pub previous_commit_id: Option<CommitId>,
}

impl Workspace {
    pub fn get_primary_key(&self) -> u128 {
        self.workspace_id.as_key()
    }

    pub fn get_secondary_key_name(&self) -> &String {
        &self.name
    }
}

