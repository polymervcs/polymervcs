use native_db::*;
use native_model::{native_model, Model};
use serde::{Serialize, Deserialize};
use uuid::Uuid;

use super::{branch::BranchId, changeset::ChangesetId};

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
pub struct WorkspaceId(Uuid);

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
#[native_model(id = 6, version = 1)]
#[native_db(
    primary_key(get_primary_key),
    secondary_key(get_secondary_key_name),
)]
pub struct Workspace {
    pub workspace_id: WorkspaceId,
    pub name: String,
    pub active_branch_id: BranchId,
    pub previous_changeset_id: Option<ChangesetId>,
}

impl Workspace {
    pub fn get_primary_key(&self) -> u128 {
        self.workspace_id.0.as_u128()
    }

    pub fn get_secondary_key_name(&self) -> &String {
        &self.name
    }
}

