use common::auth::{caller::Caller, permission::PermissionType};
use dioxus::fullstack::headers::{Authorization, authorization::Bearer};

use crate::{auth::SelfManaged, events::operation::Operation};

struct SyncDb<S> { state: S }
struct SyncDbIsAuthenticated<'a> { auth: &'a SelfManaged }
struct SyncDbHasPermissionTo<'a> { auth: &'a SelfManaged, user: Caller }

impl<'a> SyncDb<SyncDbIsAuthenticated<'a>> {
    pub fn new(auth: &'a SelfManaged) -> Self {
        Self { state: SyncDbIsAuthenticated { auth } }
    }
    pub async fn check_is_authenticated(self, bearer: &Authorization<Bearer>) -> Result<SyncDb<SyncDbHasPermissionTo<'a>>, anyhow::Error> {
        let Self { state: SyncDbIsAuthenticated { auth } } = self;
        let user = auth.authenticate(bearer).await?;
        Ok(SyncDb { state: SyncDbHasPermissionTo { auth, user } })
    }
}

impl<'a> SyncDb<SyncDbHasPermissionTo<'a>> {
    pub async fn check_has_permission_to(self) -> Result<(), anyhow::Error> {
        let Self { state: SyncDbHasPermissionTo { auth, user } } = self;
        auth.check_permission_to(&user.id, Operation::SyncDb, &[PermissionType::DbSync].into()).await?;
        Ok(())
    }
}

impl SelfManaged {
    pub async fn authorize_sync_db(&self, bearer: &Authorization<Bearer>) -> Result<(), anyhow::Error> {
        SyncDb::new(self)
            .check_is_authenticated(bearer).await?
            .check_has_permission_to().await
    }
}
