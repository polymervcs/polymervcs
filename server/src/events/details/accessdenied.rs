use common::auth::permission::PermissionType;
use serde::Serialize;

use crate::events::operation::Operation;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct AccessDenied {
    pub operation: Operation,
    pub permission_types: Vec<PermissionType>,
    pub count: u64,
}
