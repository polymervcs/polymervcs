use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::{auth::validation::serverurl::ServerUrl, db::{onetomany::branchparents::Parent, user::UserId, uuidid::uuid_id}};

use super::{activemerge::ActiveMerge, manytomany::pendingfile::PendingFile, mergedfile::MergedFile};

uuid_id! {
    pub struct WorkspaceId(pub Uuid);
}

impl WorkspaceId {
    /// The ID of the workspace database's only `Workspace` row.
    pub const ONLY: WorkspaceId = WorkspaceId(Uuid::nil());
}

#[derive(Debug, PartialEq, Serialize, Deserialize, Clone, toasty::Model)]
pub struct Workspace {
    #[key]
    pub workspace_id: WorkspaceId,
    pub name: String,
    pub user_id: UserId,
    
    pub server_url: ServerUrl,
    pub working_parent: Parent,
    pub files_matched_at: jiff::Timestamp,
    #[column(type = text)]
    pub active_merge: toasty::Json<Option<ActiveMerge>>,
    #[has_many]
    pub pending_files: toasty::Deferred<Vec<PendingFile>>,
}

impl Workspace {
    #[must_use]
    pub fn merged_files(&self) -> &[MergedFile] {
        (*self.active_merge).as_ref().map_or(&[], |active_merge| active_merge.merged_files())
    }
}
