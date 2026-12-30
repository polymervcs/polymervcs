use common::{auth::permission::PermissionType, db::user::UserId};

use crate::events::{details::accessdenied::AccessDenied, event::Event, eventdetails::EventDetails, operation::Operation};

#[derive(Debug, Clone, PartialEq, Eq, Hash)]
pub(crate) struct AccessDenial {
    pub user_id: UserId,
    pub operation: Operation,
    pub permission_types: Vec<PermissionType>,
}

impl AccessDenial {
    pub(crate) fn event(&self, count: u64) -> Event {
        Event::new(None, Some(self.user_id), EventDetails::AccessDenied(AccessDenied {
            operation: self.operation,
            permission_types: self.permission_types.clone(),
            count,
        }))
    }
}
