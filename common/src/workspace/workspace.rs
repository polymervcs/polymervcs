use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{auth::validation::serverurl::ServerUrl, db::{onetomany::branchparents::Parent, user::UserId}};

use super::{activemerge::ActiveMerge, manytomany::pendingfile::PendingFile, mergedfile::MergedFile};

#[derive(Debug, PartialEq, Serialize, Deserialize, Clone, toasty::Embed)]
pub struct WorkspaceId(pub Uuid);

impl WorkspaceId {
    pub fn default() -> Self {
        WorkspaceId(Uuid::from_u128(0u128))
    }
}

#[derive(Debug, PartialEq, Serialize, Deserialize, Clone, toasty::Model)]
pub struct Workspace {
    #[key]
    pub workspace_id: WorkspaceId,
    pub name: String,
    pub user_id: UserId,
    
    pub server_url: ServerUrl,
    pub working_parent: Parent,
    #[column(type = text)]
    pub active_merge: toasty::Json<Option<ActiveMerge>>,
    #[has_many]
    pub pending_files: toasty::Deferred<Vec<PendingFile>>,
}

impl Workspace {
    pub fn merged_files(&self) -> &[MergedFile] {
        (*self.active_merge).as_ref().map_or(&[], |active_merge| active_merge.merged_files())
    }
}
