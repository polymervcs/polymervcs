use common::auth::{servicetoken::{ServiceToken, ServiceTokenId}, validation::servicename::ServiceName};
use serde::Serialize;

#[derive(Debug, Clone, PartialEq, Serialize)]
pub(crate) struct EventServiceToken {
    pub id: ServiceTokenId,
    pub name: ServiceName,
}

impl From<ServiceToken> for EventServiceToken {
    fn from(service_token: ServiceToken) -> Self {
        Self { id: service_token.id, name: service_token.name }
    }
}
