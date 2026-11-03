use common::auth::{permission::PermissionType, user::User, webhooksecret::{WEBHOOK_SECRET_ID, WebhookSecret}};
use dioxus::fullstack::headers::{Authorization, authorization::Bearer};

use crate::auth::SelfManaged;

struct EditWebhooks<S> { state: S }
struct EditWebhooksIsAuthenticated<'a> { auth: &'a SelfManaged }
struct EditWebhooksHasPermissionTo<'a> { auth: &'a SelfManaged, user: User, }

impl<'a> EditWebhooks<EditWebhooksIsAuthenticated<'a>> {
    pub fn new(auth: &'a SelfManaged) -> Self {
        Self { state: EditWebhooksIsAuthenticated { auth } }
    }
    pub async fn check_is_authenticated(self, bearer: &Authorization<Bearer>) -> Result<EditWebhooks<EditWebhooksHasPermissionTo<'a>>, anyhow::Error> {
        let Self { state: EditWebhooksIsAuthenticated { auth } } = self;
        let (user, _) = auth.authenticate(bearer).await?;
        Ok(EditWebhooks { state: EditWebhooksHasPermissionTo { auth, user } })
    }
}

impl<'a> EditWebhooks<EditWebhooksHasPermissionTo<'a>> {
    pub async fn check_has_permission_to(self) -> Result<(), anyhow::Error> {
        let Self { state: EditWebhooksHasPermissionTo { auth, user } } = self;
        auth.check_permission_to(&user.id, &[PermissionType::WebhookEdit].into()).await?;
        Ok(())
    }
}

impl SelfManaged {
    pub async fn authorize_edit_webhooks(&self, bearer: &Authorization<Bearer>) -> Result<(), anyhow::Error> {
        EditWebhooks::new(&self)
            .check_is_authenticated(bearer).await?
            .check_has_permission_to().await
    }

    pub async fn get_webhook_secret(&self) -> Result<Option<String>, anyhow::Error> {
        let mut auth_db = self.auth_db.clone();
        let webhook_secret = WebhookSecret::filter_by_id(WEBHOOK_SECRET_ID).first().exec(&mut auth_db).await?;
        Ok(webhook_secret.map(|webhook_secret| webhook_secret.secret))
    }

    pub async fn set_webhook_secret(&self, secret: &str) -> Result<(), anyhow::Error> {
        let mut auth_db = self.auth_db.clone();
        WebhookSecret::upsert_by_id(WEBHOOK_SECRET_ID)
            .secret(secret)
            .exec(&mut auth_db).await?;
        Ok(())
    }
}
