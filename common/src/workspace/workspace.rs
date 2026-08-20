use ignorable::PartialEq;
use url::Url;
use uuid::Uuid;

use crate::{auth::validation::serverurl::ServerUrl, db::{onetomany::branchparents::Parent, user::UserId}};

use super::{activemerge::ActiveMerge, manytomany::pendingfile::PendingFile};

#[derive(Debug, PartialEq, Clone, toasty::Embed)]
pub struct WorkspaceId(pub Uuid);

impl WorkspaceId {
    pub fn default() -> Self {
        WorkspaceId(Uuid::from_u128(0u128))
    }
}

#[derive(Debug, PartialEq, Clone, toasty::Model)]
pub struct Workspace {
    #[key]
    pub workspace_id: WorkspaceId,
    pub name: String,
    pub user_id: UserId,
    
    pub server_url: ServerUrl,
    #[column(type = text)]
    pub working_parent: toasty::Json<Parent>,
    #[column(type = text)]
    pub active_merge: toasty::Json<Option<ActiveMerge>>,
    #[has_many]
    #[ignored(PartialEq)]
    pub pending_files: toasty::Deferred<Vec<PendingFile>>,
}