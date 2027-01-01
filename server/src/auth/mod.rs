//pub(crate) mod polymervcs;
pub(crate) mod selfmanaged;

use std::{collections::{HashMap, HashSet}, path::Path, sync::Arc};

use common::{auth::{ IAuth, caller::Caller, createdservicetoken::CreatedServiceToken, invite::Invite, loginsession::LoginSession, passwordreset::PasswordReset, permission::{Permission, PermissionType}, role::{Role, RoleId}, servicetoken::{ServiceToken, ServiceTokenId}, serviceuser::ServiceUser, user::User, userprofile::UserProfile, webhook::{Webhook, WebhookId}, webhooksettings::WebhookSettings, }, db::user::UserId,};
use dioxus::{fullstack::headers::{Authorization, authorization::Bearer}, prelude::*};
use jiff::Timestamp;
use jsonwebtoken::{DecodingKey, EncodingKey};
use semver::Version;
use spire_enum::prelude::*;
use url::Url;

use crate::{events::{accessdenials::AccessDenials, events::Events}, mailer::Mailer, serverstate::ServerAuth, serverconfig::{logintype::LoginType, smtpconfig::SMTP}};

#[delegated_enum(extract_variants)]
pub(crate) enum Auth {
    SelfManaged { 
        dec: DecodingKey,
        enc: EncodingKey,
        dummy_hash: String,
        auth_db : toasty::Db,
        mailer: Option<Arc<Mailer>>,
        base_url: Url,
        webhook_private_addresses: bool,
        events: Events,
        access_denials: AccessDenials,
    },
    //PolymerVCS(PolymerVCSAuth)
}

impl Auth {
    pub(crate) async fn new(server_dir: &Path, login_type: &LoginType, smtp: &Option<SMTP>, base_url: &Url, webhook_private_addresses: bool, events: &Events) -> Result<ServerAuth, anyhow::Error> {
        Ok(match login_type {
            // LoginType::PolymerVCS => {
            //     info!("PolymerVCS Auth initialized");  
            //     Auth::PolymerVCS {   
            //         client: reqwest::Client::new()
            //     } 
            // },
            LoginType::SelfManaged => Arc::new(Auth::SelfManaged(SelfManaged::new(server_dir, smtp, base_url, webhook_private_addresses, events).await?)),
        })
    }

    pub(crate) async fn notify_admins_of_update(&self, latest: &Version) -> Result<(), anyhow::Error> {
        match self {
            Auth::SelfManaged(auth) => auth.notify_admins_of_update(latest).await,
        }
    }

    pub(crate) async fn webhooks(&self) -> Result<Vec<Webhook>, anyhow::Error> {
        match self {
            Auth::SelfManaged(auth) => auth.webhooks().await,
        }
    }

    pub(crate) async fn webhook(&self, webhook_id: WebhookId) -> Result<Option<Webhook>, anyhow::Error> {
        match self {
            Auth::SelfManaged(auth) => auth.webhook(webhook_id).await,
        }
    }
}

#[delegate_impl]
impl IAuth for Auth {
    async fn authenticate(&self, bearer: &Authorization<Bearer>) -> Result<Caller, anyhow::Error>;
    async fn authorize_list_commits(&self, bearer: &Authorization<Bearer>) -> Result<(), anyhow::Error>;
    async fn authorize_create_commit(&self, bearer: &Authorization<Bearer>) -> Result<Caller, anyhow::Error>;
    async fn authorize_edit_commit_message(&self, bearer: &Authorization<Bearer>, created_by: Option<UserId>) -> Result<Caller, anyhow::Error>;
    async fn authorize_delete_commit(&self, bearer: &Authorization<Bearer>, created_by: Option<UserId>) -> Result<Caller, anyhow::Error>;
    async fn authorize_create_branch(&self, bearer: &Authorization<Bearer>) -> Result<Caller, anyhow::Error>;
    async fn authorize_rename_branch(&self, bearer: &Authorization<Bearer>, created_by: Option<UserId>) -> Result<Caller, anyhow::Error>;
    async fn authorize_delete_branch(&self, bearer: &Authorization<Bearer>, created_by: Option<UserId>) -> Result<Caller, anyhow::Error>;
    async fn authorize_sync_db(&self, bearer: &Authorization<Bearer>) -> Result<(), anyhow::Error>;
    async fn authorize_last_updated(&self, bearer: &Authorization<Bearer>) -> Result<(), anyhow::Error>;
    async fn authorize_stream_events(&self, bearer: &Authorization<Bearer>) -> Result<(), anyhow::Error>;
    async fn authorize_download_blobs(&self, bearer: &Authorization<Bearer>) -> Result<(), anyhow::Error>;
    async fn authorize_start_merge(&self, bearer: &Authorization<Bearer>) -> Result<(), anyhow::Error>;
    async fn authorize_commit_merge(&self, bearer: &Authorization<Bearer>) -> Result<(), anyhow::Error>;
    async fn authorize_list_locks(&self, bearer: &Authorization<Bearer>) -> Result<(), anyhow::Error>;
    async fn authorize_create_lock(&self, bearer: &Authorization<Bearer>) -> Result<Caller, anyhow::Error>;
    async fn authorize_release_lock(&self, bearer: &Authorization<Bearer>, created_by: Option<UserId>) -> Result<Caller, anyhow::Error>;
    async fn authorize_list_lock_rules(&self, bearer: &Authorization<Bearer>) -> Result<(), anyhow::Error>;
    async fn authorize_edit_lock_rules(&self, bearer: &Authorization<Bearer>) -> Result<Caller, anyhow::Error>;
    async fn init(&self, email: String, password: String) -> Result<(), anyhow::Error>;
    async fn needs_init(&self) -> Result<bool, anyhow::Error>;
    async fn accept_invite(&self, token: String, password: String) -> Result<LoginSession, anyhow::Error>;
    async fn resend_invite(&self, bearer: &Authorization<Bearer>, user_id: UserId) -> Result<Invite, anyhow::Error>;
    async fn reset_password(&self, token: String, password: String) -> Result<LoginSession, anyhow::Error>;
    async fn send_password_reset(&self, bearer: &Authorization<Bearer>, user_id: UserId) -> Result<PasswordReset, anyhow::Error>;
    async fn force_password_reset(&self, bearer: &Authorization<Bearer>, user_id: UserId) -> Result<Invite, anyhow::Error>;
    async fn can_request_password_reset(&self) -> Result<bool, anyhow::Error>;
    async fn request_password_reset(&self, email: String) -> Result<(), anyhow::Error>;
    async fn change_password(&self, bearer: &Authorization<Bearer>, current_password: String, new_password: String) -> Result<LoginSession, anyhow::Error>;
    async fn signin(&self, email: String, password: String) -> Result<LoginSession, anyhow::Error>;
    async fn signout(&self, bearer: &Authorization<Bearer>) -> Result<(), anyhow::Error>;
    async fn refresh(&self, refresh_token: &str, bearer: &Authorization<Bearer>) -> Result<LoginSession, anyhow::Error>;
    async fn get_permissions(&self, bearer: &Authorization<Bearer>, permission_types: Vec<PermissionType>) -> Result<HashMap<PermissionType, Permission>, anyhow::Error>;
    async fn get_all_permissions(&self, bearer: &Authorization<Bearer>) -> Result<Vec<Permission>, anyhow::Error>;
    async fn get_permissions_for_user(&self, bearer: &Authorization<Bearer>, user_id: UserId) -> Result<HashSet<PermissionType>, anyhow::Error>;
    async fn get_permissions_for_all_users(&self, bearer: &Authorization<Bearer>) -> Result<HashMap<UserId, Vec<PermissionType>>, anyhow::Error>;
    async fn get_permissions_for_all_roles(&self, bearer: &Authorization<Bearer>) -> Result<HashMap<RoleId, HashSet<PermissionType>>, anyhow::Error>;
    async fn get_all_roles(&self, bearer: &Authorization<Bearer>) -> Result<HashMap<RoleId, Role>, anyhow::Error>;
    async fn get_roles_for_all_users(&self, bearer: &Authorization<Bearer>) ->Result<HashMap<UserId, Role>, anyhow::Error>;
    async fn get_roles_for_permission_types(&self, bearer: &Authorization<Bearer>, permission_types: Vec<PermissionType>) -> Result<HashMap<PermissionType, Vec<Role>>, anyhow::Error>;
    async fn set_role_permissions(&self, bearer: &Authorization<Bearer>, role_id: RoleId, permission_types: HashSet<PermissionType>) -> Result<(RoleId, HashSet<PermissionType>), anyhow::Error>;
    async fn create_role(&self, bearer: &Authorization<Bearer>, new_role: &str) -> Result<Role, anyhow::Error>;
    async fn rename_role(&self, bearer: &Authorization<Bearer>, role_id: RoleId, name: String) -> Result<Role, anyhow::Error>;
    async fn delete_role(&self, bearer: &Authorization<Bearer>, role_id: RoleId) -> Result<(), anyhow::Error>;
    async fn get_all_users(&self, bearer: &Authorization<Bearer>) -> Result<Vec<User>, anyhow::Error>;
    async fn get_own_profile(&self, bearer: &Authorization<Bearer>) -> Result<UserProfile, anyhow::Error>;
    async fn create_user(&self, bearer: &Authorization<Bearer>, email: String, role_id: RoleId) -> Result<Invite, anyhow::Error>;
    async fn delete_user(&self, bearer: &Authorization<Bearer>, user_id: UserId) -> Result<(), anyhow::Error>;
    async fn set_user_role(&self, bearer: &Authorization<Bearer>, user_id: UserId, role_id: RoleId) -> Result<Role, anyhow::Error>;
    async fn get_all_service_users(&self, bearer: &Authorization<Bearer>) -> Result<Vec<ServiceUser>, anyhow::Error>;
    async fn create_service_user(&self, bearer: &Authorization<Bearer>, name: String, role_id: RoleId) -> Result<ServiceUser, anyhow::Error>;
    async fn set_service_user_role(&self, bearer: &Authorization<Bearer>, service_user_id: UserId, role_id: RoleId) -> Result<ServiceUser, anyhow::Error>;
    async fn delete_service_user(&self, bearer: &Authorization<Bearer>, service_user_id: UserId) -> Result<(), anyhow::Error>;
    async fn get_all_service_tokens(&self, bearer: &Authorization<Bearer>) -> Result<Vec<ServiceToken>, anyhow::Error>;
    async fn create_service_token(&self, bearer: &Authorization<Bearer>, service_user_id: UserId, name: String, expires_at: Option<Timestamp>) -> Result<CreatedServiceToken, anyhow::Error>;
    async fn revoke_service_token(&self, bearer: &Authorization<Bearer>, service_token_id: ServiceTokenId) -> Result<(), anyhow::Error>;
    async fn get_all_webhooks(&self, bearer: &Authorization<Bearer>) -> Result<Vec<Webhook>, anyhow::Error>;
    async fn create_webhook(&self, bearer: &Authorization<Bearer>, settings: WebhookSettings) -> Result<Webhook, anyhow::Error>;
    async fn update_webhook(&self, bearer: &Authorization<Bearer>, webhook_id: WebhookId, settings: WebhookSettings) -> Result<Webhook, anyhow::Error>;
    async fn delete_webhook(&self, bearer: &Authorization<Bearer>, webhook_id: WebhookId) -> Result<(), anyhow::Error>;
    async fn authorize_test_webhook(&self, bearer: &Authorization<Bearer>, webhook_id: WebhookId) -> Result<(Caller, Webhook), anyhow::Error>;
}