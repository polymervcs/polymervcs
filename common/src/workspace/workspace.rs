use chrono::{DateTime, Utc};
use fake::Opt;
use native_db::*;
use native_model::{native_model, Model};
use serde::{Serialize, Deserialize};
use url::Url;
use uuid::{NoContext, Timestamp, Uuid};

use crate::db::{branch::BranchId, commit::CommitId, file::FileId, onetomany::branchparents::Parent, repository::RepositoryId};

use super::activemerge::ActiveMerge;

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
pub struct WorkspaceId(pub Uuid);

impl WorkspaceId {
    pub fn default() -> Self {
        WorkspaceId(Uuid::from_u128(0u128))
    }

    pub fn new(time: DateTime<Utc>) -> Self {
        let timestamp = Timestamp::from_unix(NoContext, time.timestamp() as u64, time.timestamp_subsec_nanos());
        WorkspaceId(Uuid::new_v7(timestamp))
    }
}

impl ToKey for WorkspaceId {
    fn to_key(&self) -> native_db::Key {
        (&self.0).to_key()
    }
}

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
#[native_model(id = 26, version = 1)]
#[native_db(
    secondary_key(get_secondary_key_name),
)]
pub struct Workspace {
    #[primary_key]
    pub workspace_id: WorkspaceId,
    pub name: String,
    pub repository_url: Url,
    pub working_branch_id: BranchId,
    pub working_parent: Option<Parent>,
    pub active_merge: Option<ActiveMerge>,
    pub root_file_id: FileId, 
}

impl Workspace {
    pub fn get_secondary_key_name(&self) -> &String {
        &self.name
    }
}

