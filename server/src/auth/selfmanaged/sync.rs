use dioxus::fullstack::headers::{Authorization, authorization::Bearer};

use crate::auth::SelfManaged;

struct SyncDb<S> { state: S }
struct SyncDbIsAuthenticated<'a> { auth: &'a SelfManaged }

impl<'a> SyncDb<SyncDbIsAuthenticated<'a>> {
    pub fn new(auth: &'a SelfManaged) -> Self {
        Self { state: SyncDbIsAuthenticated { auth } }
    }
    pub async fn check_is_authenticated(self, bearer: &Authorization<Bearer>) -> Result<(), anyhow::Error> {
        let Self { state: SyncDbIsAuthenticated { auth } } = self;
        auth.authenticate(bearer).await?;
        Ok(())
    }
}

impl SelfManaged {
    pub async fn authorize_sync_db(&self, bearer: &Authorization<Bearer>) -> Result<(), anyhow::Error> {
        SyncDb::new(&self)
            .check_is_authenticated(bearer).await
    }
}
