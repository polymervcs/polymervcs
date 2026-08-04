use url::Url;
use uuid::Uuid;

use crate::db::{onetomany::branchparents::Parent, user::UserId};

use super::activemerge::ActiveMerge;

#[derive(Debug, Clone, PartialEq, toasty::Embed)]
pub struct WorkspaceId(pub Uuid);

impl WorkspaceId {
    pub fn default() -> Self {
        WorkspaceId(Uuid::from_u128(0u128))
    }
}

#[derive(Debug, Clone, PartialEq, toasty::Model)]
pub struct Workspace {
    #[key]
    pub workspace_id: WorkspaceId,
    pub name: String,
    pub user_id: UserId,
    #[column(type = text)]
    pub repository_url: toasty::Json<Url>,
    #[column(type = text)]
    pub working_parent: toasty::Json<Parent>,
    #[column(type = text)]
    pub active_merge: Option<toasty::Json<ActiveMerge>>,
}
