use chrono::{DateTime, Utc};
use native_db::*;
use native_model::{native_model, Model};
use serde::{Serialize, Deserialize};
use url::Url;
use uuid::{NoContext, Timestamp, Uuid};

use crate::{auth::user::User, db::{branch::BranchId, file::FileId, onetomany::branchparents::Parent, repository::Repository, user::UserId}};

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
    fn to_key(&self) -> Key {
        Key::new(self.0.as_bytes().to_vec())
    }

    fn key_names() -> Vec<String> {
        vec!["uuid".to_string()]
    }
}

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
#[native_model(id = 26, version = 1)]
#[native_db]
pub struct Workspace {
    #[primary_key]
    pub workspace_id: WorkspaceId,
    #[secondary_key]
    pub name: String,
    pub user_id: UserId,
    pub repository_url: Url,
    pub working_branch_id: BranchId,
    pub working_parent: Option<Parent>,
    pub active_merge: Option<ActiveMerge>,
    pub root_file_id: FileId, 
}
