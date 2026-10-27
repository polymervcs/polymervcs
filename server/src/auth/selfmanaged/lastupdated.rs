use dioxus::fullstack::headers::{Authorization, authorization::Bearer};

use crate::auth::SelfManaged;

struct LastUpdated<S> { state: S }
struct LastUpdatedIsAuthenticated<'a> { auth: &'a SelfManaged }

impl<'a> LastUpdated<LastUpdatedIsAuthenticated<'a>> {
    pub fn new(auth: &'a SelfManaged) -> Self {
        Self { state: LastUpdatedIsAuthenticated { auth } }
    }
    pub async fn check_is_authenticated(self, bearer: &Authorization<Bearer>) -> Result<(), anyhow::Error> {
        let Self { state: LastUpdatedIsAuthenticated { auth } } = self;
        auth.authenticate(bearer).await?;
        Ok(())
    }
}

impl SelfManaged {
    pub async fn authorize_last_updated(&self, bearer: &Authorization<Bearer>) -> Result<(), anyhow::Error> {
        LastUpdated::new(&self)
            .check_is_authenticated(bearer).await
    }
}
