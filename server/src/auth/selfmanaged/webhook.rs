use common::{auth::{caller::Caller, eventtype::EventType, permission::PermissionType, validation::webhookurl::WebhookUrl, webhook::{Webhook, WebhookId}, webhooksettings::WebhookSettings}, db::lockrulematcher::compile_branch_pattern};
use dioxus::{fullstack::headers::{Authorization, authorization::Bearer}, prelude::*};
use itertools::Itertools;
use jiff::Timestamp;

use crate::{auth::SelfManaged, db::op::lockrule::trim_lines, events::operation::Operation, webhooks::privateaddress::has_private_host};

struct GetAllWebhooks<S> { state: S }
struct GetAllWebhooksIsAuthenticated<'a> { auth: &'a SelfManaged }
struct GetAllWebhooksHasPermission<'a> { auth: &'a SelfManaged, user: Caller }
struct GetAllWebhooksReady<'a> { auth: &'a SelfManaged }

impl<'a> GetAllWebhooks<GetAllWebhooksIsAuthenticated<'a>> {
    pub fn new(auth: &'a SelfManaged) -> Self {
        Self { state: GetAllWebhooksIsAuthenticated { auth } }
    }
    pub async fn check_is_authenticated(self, bearer: &Authorization<Bearer>) -> Result<GetAllWebhooks<GetAllWebhooksHasPermission<'a>>, anyhow::Error> {
        let Self { state: GetAllWebhooksIsAuthenticated { auth } } = self;
        let user = auth.authenticate(bearer).await?;
        Ok(GetAllWebhooks { state: GetAllWebhooksHasPermission { auth, user } })
    }
}

impl<'a> GetAllWebhooks<GetAllWebhooksHasPermission<'a>> {
    pub async fn check_has_permission_to(self) -> Result<GetAllWebhooks<GetAllWebhooksReady<'a>>, anyhow::Error> {
        let Self { state: GetAllWebhooksHasPermission { auth, user } } = self;
        auth.check_permission_to(&user.id, Operation::GetAllWebhooks, &[PermissionType::WebhookList].into()).await?;
        Ok(GetAllWebhooks { state: GetAllWebhooksReady { auth } })
    }
}

impl<'a> GetAllWebhooks<GetAllWebhooksReady<'a>> {
    pub async fn get_all_webhooks(self) -> Result<Vec<Webhook>, anyhow::Error> {
        let Self { state: GetAllWebhooksReady { auth } } = self;
        let mut webhooks = auth.webhooks().await?;
        webhooks.sort_by(|a, b| a.name.cmp(&b.name));
        Ok(webhooks)
    }
}

// Settings that were checked, in the form they're saved
struct CheckedSettings {
    name: String,
    url: WebhookUrl,
    event_types: Vec<EventType>,
    branch_patterns: Vec<String>,
    enabled: bool,
}

struct CreateWebhook<S> { state: S }
struct CreateWebhookIsAuthenticated<'a> { auth: &'a SelfManaged, settings: WebhookSettings }
struct CreateWebhookHasPermission<'a> { auth: &'a SelfManaged, settings: WebhookSettings, created_by: Caller }
struct CreateWebhookSettingsAreValid<'a> { auth: &'a SelfManaged, settings: WebhookSettings, created_by: Caller }
struct CreateWebhookNameIsAvailable<'a> { auth: &'a SelfManaged, settings: CheckedSettings, created_by: Caller }
struct CreateWebhookReady<'a> { auth: &'a SelfManaged, settings: CheckedSettings, created_by: Caller }

impl<'a> CreateWebhook<CreateWebhookIsAuthenticated<'a>> {
    pub fn new(auth: &'a SelfManaged, settings: WebhookSettings) -> Self {
        Self { state: CreateWebhookIsAuthenticated { auth, settings } }
    }
    pub async fn check_is_authenticated(self, bearer: &Authorization<Bearer>) -> Result<CreateWebhook<CreateWebhookHasPermission<'a>>, anyhow::Error> {
        let Self { state: CreateWebhookIsAuthenticated { auth, settings } } = self;
        let created_by = auth.authenticate(bearer).await?;
        Ok(CreateWebhook { state: CreateWebhookHasPermission { auth, settings, created_by } })
    }
}

impl<'a> CreateWebhook<CreateWebhookHasPermission<'a>> {
    pub async fn check_has_permission_to(self) -> Result<CreateWebhook<CreateWebhookSettingsAreValid<'a>>, anyhow::Error> {
        let Self { state: CreateWebhookHasPermission { auth, settings, created_by } } = self;
        auth.check_permission_to(&created_by.id, Operation::CreateWebhook, &[PermissionType::WebhookEdit].into()).await?;
        Ok(CreateWebhook { state: CreateWebhookSettingsAreValid { auth, settings, created_by } })
    }
}

impl<'a> CreateWebhook<CreateWebhookSettingsAreValid<'a>> {
    pub fn check_settings_are_valid(self) -> Result<CreateWebhook<CreateWebhookNameIsAvailable<'a>>, anyhow::Error> {
        let Self { state: CreateWebhookSettingsAreValid { auth, settings, created_by } } = self;
        let settings = auth.check_webhook_settings(settings)?;
        Ok(CreateWebhook { state: CreateWebhookNameIsAvailable { auth, settings, created_by } })
    }
}

impl<'a> CreateWebhook<CreateWebhookNameIsAvailable<'a>> {
    pub async fn check_name_is_available(self) -> Result<CreateWebhook<CreateWebhookReady<'a>>, anyhow::Error> {
        let Self { state: CreateWebhookNameIsAvailable { auth, settings, created_by } } = self;
        auth.check_webhook_name_is_available(&settings.name, None).await?;
        Ok(CreateWebhook { state: CreateWebhookReady { auth, settings, created_by } })
    }
}

impl<'a> CreateWebhook<CreateWebhookReady<'a>> {
    pub async fn create_webhook(self) -> Result<Webhook, anyhow::Error> {
        let Self { state: CreateWebhookReady { auth, settings, created_by } } = self;
        let mut auth_db = auth.auth_db.clone();

        let webhook = toasty::create!(Webhook {
            id: WebhookId::new(&Timestamp::now()),
            name: settings.name,
            url: settings.url,
            event_types: settings.event_types,
            branch_patterns: settings.branch_patterns,
            enabled: settings.enabled,
        }).exec(&mut auth_db).await?;

        info!("{} created the {} webhook", created_by.name, webhook.name);

        Ok(webhook)
    }
}

struct UpdateWebhook<S> { state: S }
struct UpdateWebhookIsAuthenticated<'a> { auth: &'a SelfManaged, webhook_id: WebhookId, settings: WebhookSettings }
struct UpdateWebhookHasPermission<'a> { auth: &'a SelfManaged, webhook_id: WebhookId, settings: WebhookSettings, updated_by: Caller }
struct UpdateWebhookWebhookExists<'a> { auth: &'a SelfManaged, webhook_id: WebhookId, settings: WebhookSettings, updated_by: Caller }
struct UpdateWebhookSettingsAreValid<'a> { auth: &'a SelfManaged, webhook: Webhook, settings: WebhookSettings, updated_by: Caller }
struct UpdateWebhookNameIsAvailable<'a> { auth: &'a SelfManaged, webhook: Webhook, settings: CheckedSettings, updated_by: Caller }
struct UpdateWebhookReady<'a> { auth: &'a SelfManaged, webhook: Webhook, settings: CheckedSettings, updated_by: Caller }

impl<'a> UpdateWebhook<UpdateWebhookIsAuthenticated<'a>> {
    pub fn new(auth: &'a SelfManaged, webhook_id: WebhookId, settings: WebhookSettings) -> Self {
        Self { state: UpdateWebhookIsAuthenticated { auth, webhook_id, settings } }
    }
    pub async fn check_is_authenticated(self, bearer: &Authorization<Bearer>) -> Result<UpdateWebhook<UpdateWebhookHasPermission<'a>>, anyhow::Error> {
        let Self { state: UpdateWebhookIsAuthenticated { auth, webhook_id, settings } } = self;
        let updated_by = auth.authenticate(bearer).await?;
        Ok(UpdateWebhook { state: UpdateWebhookHasPermission { auth, webhook_id, settings, updated_by } })
    }
}

impl<'a> UpdateWebhook<UpdateWebhookHasPermission<'a>> {
    pub async fn check_has_permission_to(self) -> Result<UpdateWebhook<UpdateWebhookWebhookExists<'a>>, anyhow::Error> {
        let Self { state: UpdateWebhookHasPermission { auth, webhook_id, settings, updated_by } } = self;
        auth.check_permission_to(&updated_by.id, Operation::UpdateWebhook, &[PermissionType::WebhookEdit].into()).await?;
        Ok(UpdateWebhook { state: UpdateWebhookWebhookExists { auth, webhook_id, settings, updated_by } })
    }
}

impl<'a> UpdateWebhook<UpdateWebhookWebhookExists<'a>> {
    pub async fn check_webhook_exists(self) -> Result<UpdateWebhook<UpdateWebhookSettingsAreValid<'a>>, anyhow::Error> {
        let Self { state: UpdateWebhookWebhookExists { auth, webhook_id, settings, updated_by } } = self;
        let webhook = auth.find_webhook(webhook_id).await?;
        Ok(UpdateWebhook { state: UpdateWebhookSettingsAreValid { auth, webhook, settings, updated_by } })
    }
}

impl<'a> UpdateWebhook<UpdateWebhookSettingsAreValid<'a>> {
    pub fn check_settings_are_valid(self) -> Result<UpdateWebhook<UpdateWebhookNameIsAvailable<'a>>, anyhow::Error> {
        let Self { state: UpdateWebhookSettingsAreValid { auth, webhook, settings, updated_by } } = self;
        let settings = auth.check_webhook_settings(settings)?;
        Ok(UpdateWebhook { state: UpdateWebhookNameIsAvailable { auth, webhook, settings, updated_by } })
    }
}

impl<'a> UpdateWebhook<UpdateWebhookNameIsAvailable<'a>> {
    pub async fn check_name_is_available(self) -> Result<UpdateWebhook<UpdateWebhookReady<'a>>, anyhow::Error> {
        let Self { state: UpdateWebhookNameIsAvailable { auth, webhook, settings, updated_by } } = self;
        auth.check_webhook_name_is_available(&settings.name, Some(webhook.id)).await?;
        Ok(UpdateWebhook { state: UpdateWebhookReady { auth, webhook, settings, updated_by } })
    }
}

impl<'a> UpdateWebhook<UpdateWebhookReady<'a>> {
    pub async fn update_webhook(self) -> Result<Webhook, anyhow::Error> {
        let Self { state: UpdateWebhookReady { auth, mut webhook, settings, updated_by } } = self;
        let mut auth_db = auth.auth_db.clone();

        let old_name = webhook.name.clone();
        toasty::update!(webhook {
            name: settings.name,
            url: settings.url,
            event_types: settings.event_types,
            branch_patterns: settings.branch_patterns,
            enabled: settings.enabled,
        }).exec(&mut auth_db).await?;

        if webhook.name == old_name {
            info!("{} changed the {} webhook", updated_by.name, webhook.name);
        } else {
            info!("{} changed the {} webhook, now named {}", updated_by.name, old_name, webhook.name);
        }

        Ok(webhook)
    }
}

struct DeleteWebhook<S> { state: S }
struct DeleteWebhookIsAuthenticated<'a> { auth: &'a SelfManaged, webhook_id: WebhookId }
struct DeleteWebhookHasPermission<'a> { auth: &'a SelfManaged, webhook_id: WebhookId, deleted_by: Caller }
struct DeleteWebhookWebhookExists<'a> { auth: &'a SelfManaged, webhook_id: WebhookId, deleted_by: Caller }
struct DeleteWebhookReady<'a> { auth: &'a SelfManaged, webhook: Webhook, deleted_by: Caller }

impl<'a> DeleteWebhook<DeleteWebhookIsAuthenticated<'a>> {
    pub fn new(auth: &'a SelfManaged, webhook_id: WebhookId) -> Self {
        Self { state: DeleteWebhookIsAuthenticated { auth, webhook_id } }
    }
    pub async fn check_is_authenticated(self, bearer: &Authorization<Bearer>) -> Result<DeleteWebhook<DeleteWebhookHasPermission<'a>>, anyhow::Error> {
        let Self { state: DeleteWebhookIsAuthenticated { auth, webhook_id } } = self;
        let deleted_by = auth.authenticate(bearer).await?;
        Ok(DeleteWebhook { state: DeleteWebhookHasPermission { auth, webhook_id, deleted_by } })
    }
}

impl<'a> DeleteWebhook<DeleteWebhookHasPermission<'a>> {
    pub async fn check_has_permission_to(self) -> Result<DeleteWebhook<DeleteWebhookWebhookExists<'a>>, anyhow::Error> {
        let Self { state: DeleteWebhookHasPermission { auth, webhook_id, deleted_by } } = self;
        auth.check_permission_to(&deleted_by.id, Operation::DeleteWebhook, &[PermissionType::WebhookEdit].into()).await?;
        Ok(DeleteWebhook { state: DeleteWebhookWebhookExists { auth, webhook_id, deleted_by } })
    }
}

impl<'a> DeleteWebhook<DeleteWebhookWebhookExists<'a>> {
    pub async fn check_webhook_exists(self) -> Result<DeleteWebhook<DeleteWebhookReady<'a>>, anyhow::Error> {
        let Self { state: DeleteWebhookWebhookExists { auth, webhook_id, deleted_by } } = self;
        let webhook = auth.find_webhook(webhook_id).await?;
        Ok(DeleteWebhook { state: DeleteWebhookReady { auth, webhook, deleted_by } })
    }
}

impl<'a> DeleteWebhook<DeleteWebhookReady<'a>> {
    pub async fn delete_webhook(self) -> Result<(), anyhow::Error> {
        let Self { state: DeleteWebhookReady { auth, webhook, deleted_by } } = self;
        let mut auth_db = auth.auth_db.clone();

        Webhook::filter_by_id(webhook.id).delete().exec(&mut auth_db).await?;

        info!("{} deleted the {} webhook", deleted_by.name, webhook.name);

        Ok(())
    }
}

struct TestWebhook<S> { state: S }
struct TestWebhookIsAuthenticated<'a> { auth: &'a SelfManaged, webhook_id: WebhookId }
struct TestWebhookHasPermission<'a> { auth: &'a SelfManaged, webhook_id: WebhookId, tested_by: Caller }
struct TestWebhookWebhookExists<'a> { auth: &'a SelfManaged, webhook_id: WebhookId, tested_by: Caller }

impl<'a> TestWebhook<TestWebhookIsAuthenticated<'a>> {
    pub fn new(auth: &'a SelfManaged, webhook_id: WebhookId) -> Self {
        Self { state: TestWebhookIsAuthenticated { auth, webhook_id } }
    }
    pub async fn check_is_authenticated(self, bearer: &Authorization<Bearer>) -> Result<TestWebhook<TestWebhookHasPermission<'a>>, anyhow::Error> {
        let Self { state: TestWebhookIsAuthenticated { auth, webhook_id } } = self;
        let tested_by = auth.authenticate(bearer).await?;
        Ok(TestWebhook { state: TestWebhookHasPermission { auth, webhook_id, tested_by } })
    }
}

impl<'a> TestWebhook<TestWebhookHasPermission<'a>> {
    pub async fn check_has_permission_to(self) -> Result<TestWebhook<TestWebhookWebhookExists<'a>>, anyhow::Error> {
        let Self { state: TestWebhookHasPermission { auth, webhook_id, tested_by } } = self;
        auth.check_permission_to(&tested_by.id, Operation::TestWebhook, &[PermissionType::WebhookEdit].into()).await?;
        Ok(TestWebhook { state: TestWebhookWebhookExists { auth, webhook_id, tested_by } })
    }
}

impl<'a> TestWebhook<TestWebhookWebhookExists<'a>> {
    pub async fn check_webhook_exists(self) -> Result<(Caller, Webhook), anyhow::Error> {
        let Self { state: TestWebhookWebhookExists { auth, webhook_id, tested_by } } = self;
        let webhook = auth.find_webhook(webhook_id).await?;
        Ok((tested_by, webhook))
    }
}

fn bad_request(message: impl Into<String>) -> anyhow::Error {
    HttpError::new(StatusCode::BAD_REQUEST, message.into()).into()
}

impl SelfManaged {
    pub(crate) async fn webhooks(&self) -> Result<Vec<Webhook>, anyhow::Error> {
        let mut auth_db = self.auth_db.clone();
        Ok(Webhook::all().exec(&mut auth_db).await?)
    }

    pub(crate) async fn webhook(&self, webhook_id: WebhookId) -> Result<Option<Webhook>, anyhow::Error> {
        let mut auth_db = self.auth_db.clone();
        Ok(Webhook::filter_by_id(webhook_id).first().exec(&mut auth_db).await?)
    }

    async fn find_webhook(&self, webhook_id: WebhookId) -> Result<Webhook, anyhow::Error> {
        match self.webhook(webhook_id).await? {
            Some(webhook) => Ok(webhook),
            None => Err(HttpError::new(StatusCode::NOT_FOUND, "That webhook no longer exists").into()),
        }
    }

    // `webhook_id` is the webhook that's being changed, which can keep its name
    async fn check_webhook_name_is_available(&self, name: &str, webhook_id: Option<WebhookId>) -> Result<(), anyhow::Error> {
        let mut auth_db = self.auth_db.clone();
        match Webhook::filter_by_name(name).first().exec(&mut auth_db).await? {
            Some(existing) if Some(existing.id) != webhook_id => Err(HttpError::new(StatusCode::CONFLICT, "A webhook with that name already exists").into()),
            _ => Ok(()),
        }
    }

    fn check_webhook_settings(&self, settings: WebhookSettings) -> Result<CheckedSettings, anyhow::Error> {
        let WebhookSettings { name, url, event_types, branch_patterns, enabled } = settings;

        let name = name.trim().to_owned();
        WebhookSettings::validate_name(&name).map_err(bad_request)?;

        let url = WebhookUrl::try_new(url).map_err(|err| bad_request(err.to_string()))?;
        if !self.webhook_private_addresses && has_private_host(&url.to_url()?) {
            return Err(bad_request("This server doesn't let webhooks send to private addresses. Its webhook_private_addresses setting allows them."));
        }

        WebhookSettings::validate_event_types(&event_types).map_err(bad_request)?;
        let event_types = event_types.into_iter().unique().collect();

        let branch_patterns: Vec<String> = trim_lines(branch_patterns).into_iter().unique().collect();
        for pattern in &branch_patterns {
            WebhookSettings::validate_branch_pattern(pattern).map_err(|reason| bad_request(format!("Branch \"{pattern}\": {reason}")))?;
            compile_branch_pattern(pattern).map_err(|err| bad_request(format!("Branch \"{pattern}\": {}", err.kind())))?;
        }

        Ok(CheckedSettings { name, url, event_types, branch_patterns, enabled })
    }

    pub(crate) async fn get_all_webhooks(&self, bearer: &Authorization<Bearer>) -> Result<Vec<Webhook>, anyhow::Error> {
        GetAllWebhooks::new(self)
            .check_is_authenticated(bearer).await?
            .check_has_permission_to().await?
            .get_all_webhooks().await
    }

    pub(crate) async fn create_webhook(&self, bearer: &Authorization<Bearer>, settings: WebhookSettings) -> Result<Webhook, anyhow::Error> {
        CreateWebhook::new(self, settings)
            .check_is_authenticated(bearer).await?
            .check_has_permission_to().await?
            .check_settings_are_valid()?
            .check_name_is_available().await?
            .create_webhook().await
    }

    pub(crate) async fn update_webhook(&self, bearer: &Authorization<Bearer>, webhook_id: WebhookId, settings: WebhookSettings) -> Result<Webhook, anyhow::Error> {
        UpdateWebhook::new(self, webhook_id, settings)
            .check_is_authenticated(bearer).await?
            .check_has_permission_to().await?
            .check_webhook_exists().await?
            .check_settings_are_valid()?
            .check_name_is_available().await?
            .update_webhook().await
    }

    pub(crate) async fn delete_webhook(&self, bearer: &Authorization<Bearer>, webhook_id: WebhookId) -> Result<(), anyhow::Error> {
        DeleteWebhook::new(self, webhook_id)
            .check_is_authenticated(bearer).await?
            .check_has_permission_to().await?
            .check_webhook_exists().await?
            .delete_webhook().await
    }

    pub(crate) async fn authorize_test_webhook(&self, bearer: &Authorization<Bearer>, webhook_id: WebhookId) -> Result<(Caller, Webhook), anyhow::Error> {
        TestWebhook::new(self, webhook_id)
            .check_is_authenticated(bearer).await?
            .check_has_permission_to().await?
            .check_webhook_exists().await
    }
}
