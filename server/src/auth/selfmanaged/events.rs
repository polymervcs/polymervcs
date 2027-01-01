use common::auth::{caller::Caller, permission::PermissionType};
use dioxus::fullstack::headers::{Authorization, authorization::Bearer};

use crate::{auth::SelfManaged, events::operation::Operation};

struct StreamEvents<S> { state: S }
struct StreamEventsIsAuthenticated<'a> { auth: &'a SelfManaged }
struct StreamEventsHasPermissionTo<'a> { auth: &'a SelfManaged, user: Caller }

impl<'a> StreamEvents<StreamEventsIsAuthenticated<'a>> {
    pub fn new(auth: &'a SelfManaged) -> Self {
        Self { state: StreamEventsIsAuthenticated { auth } }
    }
    pub async fn check_is_authenticated(self, bearer: &Authorization<Bearer>) -> Result<StreamEvents<StreamEventsHasPermissionTo<'a>>, anyhow::Error> {
        let Self { state: StreamEventsIsAuthenticated { auth } } = self;
        let user = auth.authenticate(bearer).await?;
        Ok(StreamEvents { state: StreamEventsHasPermissionTo { auth, user } })
    }
}

impl<'a> StreamEvents<StreamEventsHasPermissionTo<'a>> {
    pub async fn check_has_permission_to(self) -> Result<(), anyhow::Error> {
        let Self { state: StreamEventsHasPermissionTo { auth, user } } = self;
        auth.check_permission_to(&user.id, Operation::StreamEvents, &[PermissionType::EventStream].into()).await?;
        Ok(())
    }
}

impl SelfManaged {
    pub async fn authorize_stream_events(&self, bearer: &Authorization<Bearer>) -> Result<(), anyhow::Error> {
        StreamEvents::new(self)
            .check_is_authenticated(bearer).await?
            .check_has_permission_to().await
    }
}
