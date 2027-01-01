use common::{auth::{serviceuser::ServiceUser, validation::servicename::ServiceName}, db::user::UserId};
use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct EventServiceUser {
    pub id: UserId,
    pub name: ServiceName,
}

impl From<ServiceUser> for EventServiceUser {
    fn from(service_user: ServiceUser) -> Self {
        Self { id: service_user.id, name: service_user.name }
    }
}
