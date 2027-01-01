pub mod validation;

pub mod caller;
pub mod createdservicetoken;
pub mod eventtype;
pub mod invite;
pub mod invitetoken;
pub mod linkdelivery;
pub mod loginsession;
pub mod passwordreset;
pub mod passwordresettoken;
pub mod permission;
pub mod refreshtoken;
pub mod requiredclaims;
pub mod role;
pub mod rolepermission;
pub mod servicetoken;
pub mod serviceuser;
pub mod session;
pub mod user;
pub mod userprofile;
pub mod userrole;
pub mod webhook;
pub mod webhooksettings;
pub mod webhooktestresult;

use std::{collections::{HashMap, HashSet}, future::Future, time::Duration};

use dioxus::fullstack::headers::{Authorization, authorization::Bearer};
use jiff::Timestamp;
use validator::ValidationError;
pub use zxcvbn::Score;
use zxcvbn::zxcvbn;

use crate::{auth::{caller::Caller, createdservicetoken::CreatedServiceToken, invite::Invite, loginsession::LoginSession, passwordreset::PasswordReset, permission::{Permission, PermissionType}, role::{Role, RoleId}, servicetoken::{ServiceToken, ServiceTokenId}, serviceuser::ServiceUser, user::User, userprofile::UserProfile, webhook::{Webhook, WebhookId}, webhooksettings::WebhookSettings}, db::user::UserId};

pub const REFRESH_TOKEN_TTL: Duration = Duration::from_hours(24);
pub const AUTH_TOKEN_TTL: Duration = Duration::from_hours(1);
pub const INVITE_TOKEN_TTL: Duration = Duration::from_hours(24 * 7);
pub const PASSWORD_RESET_TOKEN_TTL: Duration = Duration::from_hours(24);

pub const CLIENT_REFRESH_CHECK_INTERVAL: Duration = Duration::from_mins(5);

pub fn validate_password(password: &str) -> Result<(), ValidationError>{
    match get_password_strength(password) {
        Score::Three | Score::Four => Ok(()),
        _ => Err(ValidationError::new("Password too weak")),
    }
}

#[must_use]
pub fn get_password_strength(password: &str) -> Score {
    zxcvbn(password, &[]).score()
}

pub trait IAuth {
    fn authenticate(&self, bearer: &Authorization<Bearer>) -> impl Future<Output = Result<Caller, anyhow::Error>> + Send;
    fn authorize_list_commits(&self, bearer: &Authorization<Bearer>) -> impl Future<Output = Result<(), anyhow::Error>> + Send;
    fn authorize_create_commit(&self, bearer: &Authorization<Bearer>) -> impl Future<Output = Result<Caller, anyhow::Error>> + Send;
    fn authorize_edit_commit_message(&self, bearer: &Authorization<Bearer>, created_by: Option<UserId>) -> impl Future<Output = Result<Caller, anyhow::Error>> + Send;
    fn authorize_delete_commit(&self, bearer: &Authorization<Bearer>, created_by: Option<UserId>) -> impl Future<Output = Result<Caller, anyhow::Error>> + Send;
    fn authorize_create_branch(&self, bearer: &Authorization<Bearer>) -> impl Future<Output = Result<Caller, anyhow::Error>> + Send;
    fn authorize_rename_branch(&self, bearer: &Authorization<Bearer>, created_by: Option<UserId>) -> impl Future<Output = Result<Caller, anyhow::Error>> + Send;
    fn authorize_delete_branch(&self, bearer: &Authorization<Bearer>, created_by: Option<UserId>) -> impl Future<Output = Result<Caller, anyhow::Error>> + Send;
    fn authorize_sync_db(&self, bearer: &Authorization<Bearer>) -> impl Future<Output = Result<(), anyhow::Error>> + Send;
    fn authorize_last_updated(&self, bearer: &Authorization<Bearer>) -> impl Future<Output = Result<(), anyhow::Error>> + Send;
    fn authorize_stream_events(&self, bearer: &Authorization<Bearer>) -> impl Future<Output = Result<(), anyhow::Error>> + Send;
    fn authorize_download_blobs(&self, bearer: &Authorization<Bearer>) -> impl Future<Output = Result<(), anyhow::Error>> + Send;
    fn authorize_start_merge(&self, bearer: &Authorization<Bearer>) -> impl Future<Output = Result<(), anyhow::Error>> + Send;
    fn authorize_commit_merge(&self, bearer: &Authorization<Bearer>) -> impl Future<Output = Result<(), anyhow::Error>> + Send;
    fn authorize_list_locks(&self, bearer: &Authorization<Bearer>) -> impl Future<Output = Result<(), anyhow::Error>> + Send;
    fn authorize_create_lock(&self, bearer: &Authorization<Bearer>) -> impl Future<Output = Result<Caller, anyhow::Error>> + Send;
    fn authorize_release_lock(&self, bearer: &Authorization<Bearer>, created_by: Option<UserId>) -> impl Future<Output = Result<Caller, anyhow::Error>> + Send;
    fn authorize_list_lock_rules(&self, bearer: &Authorization<Bearer>) -> impl Future<Output = Result<(), anyhow::Error>> + Send;
    fn authorize_edit_lock_rules(&self, bearer: &Authorization<Bearer>) -> impl Future<Output = Result<Caller, anyhow::Error>> + Send;
    fn init(&self, email: String, password: String) -> impl Future<Output = Result<(), anyhow::Error>> + Send;
    fn needs_init(&self) -> impl Future<Output = Result<bool, anyhow::Error>> + Send;
    fn accept_invite(&self, token: String, password: String) -> impl Future<Output = Result<LoginSession, anyhow::Error>> + Send;
    fn resend_invite(&self, bearer: &Authorization<Bearer>, user_id: UserId) -> impl Future<Output = Result<Invite, anyhow::Error>> + Send;
    fn reset_password(&self, token: String, password: String) -> impl Future<Output = Result<LoginSession, anyhow::Error>> + Send;
    fn send_password_reset(&self, bearer: &Authorization<Bearer>, user_id: UserId) -> impl Future<Output = Result<PasswordReset, anyhow::Error>> + Send;
    fn force_password_reset(&self, bearer: &Authorization<Bearer>, user_id: UserId) -> impl Future<Output = Result<Invite, anyhow::Error>> + Send;
    fn can_request_password_reset(&self) -> impl Future<Output = Result<bool, anyhow::Error>> + Send;
    fn request_password_reset(&self, email: String) -> impl Future<Output = Result<(), anyhow::Error>> + Send;
    fn change_password(&self, bearer: &Authorization<Bearer>, current_password: String, new_password: String) -> impl Future<Output = Result<LoginSession, anyhow::Error>> + Send;
    fn signin(&self, email: String, password: String) -> impl Future<Output = Result<LoginSession, anyhow::Error>> + Send;
    fn signout(&self, bearer: &Authorization<Bearer>) -> impl Future<Output = Result<(), anyhow::Error>> + Send;
    fn refresh(&self, refresh_token: &str, bearer: &Authorization<Bearer>) -> impl Future<Output = Result<LoginSession, anyhow::Error>> + Send;
    fn get_permissions(&self, bearer: &Authorization<Bearer>, permission_types: Vec<PermissionType>) -> impl Future<Output = Result<HashMap<PermissionType, Permission>, anyhow::Error>> + Send;
    fn get_all_permissions(&self, bearer: &Authorization<Bearer>) -> impl Future<Output = Result<Vec<Permission>, anyhow::Error>> + Send;
    fn get_permissions_for_user(&self, bearer: &Authorization<Bearer>, user_id: UserId) -> impl Future<Output = Result<HashSet<PermissionType>, anyhow::Error>> + Send;
    fn get_permissions_for_all_users(&self, bearer: &Authorization<Bearer>) -> impl Future<Output = Result<HashMap<UserId, Vec<PermissionType>>, anyhow::Error>> + Send;
    fn get_permissions_for_all_roles(&self, bearer: &Authorization<Bearer>) -> impl Future<Output = Result<HashMap<RoleId, HashSet<PermissionType>>, anyhow::Error>> + Send;
    fn get_all_roles(&self, bearer: &Authorization<Bearer>) -> impl Future<Output = Result<HashMap<RoleId, Role>, anyhow::Error>> + Send;
    fn get_roles_for_all_users(&self, bearer: &Authorization<Bearer>) -> impl Future<Output = Result<HashMap<UserId, Role>, anyhow::Error>> + Send;
    fn get_roles_for_permission_types(&self, bearer: &Authorization<Bearer>, permission_types: Vec<PermissionType>) -> impl Future<Output = Result<HashMap<PermissionType, Vec<Role>>, anyhow::Error>> + Send;
    fn set_role_permissions(&self, bearer: &Authorization<Bearer>, role_id: RoleId, permission_types: HashSet<PermissionType>) -> impl Future<Output = Result<(RoleId, HashSet<PermissionType>), anyhow::Error>> + Send;
    fn create_role(&self, bearer: &Authorization<Bearer>, new_role: &str) -> impl Future<Output = Result<Role, anyhow::Error>> + Send;
    fn rename_role(&self, bearer: &Authorization<Bearer>, role_id: RoleId, name: String) -> impl Future<Output = Result<Role, anyhow::Error>> + Send;
    fn delete_role(&self, bearer: &Authorization<Bearer>, role_id: RoleId) -> impl Future<Output = Result<(), anyhow::Error>> + Send;
    fn get_all_users(&self, bearer: &Authorization<Bearer>) -> impl Future<Output = Result<Vec<User>, anyhow::Error>> + Send;
    fn get_own_profile(&self, bearer: &Authorization<Bearer>) -> impl Future<Output = Result<UserProfile, anyhow::Error>> + Send;
    fn create_user(&self, bearer: &Authorization<Bearer>, email: String, role_id: RoleId) -> impl Future<Output = Result<Invite, anyhow::Error>> + Send;
    fn delete_user(&self, bearer: &Authorization<Bearer>, user_id: UserId) -> impl Future<Output = Result<(), anyhow::Error>> + Send;
    fn set_user_role(&self, bearer: &Authorization<Bearer>, user_id: UserId, role_id: RoleId) -> impl Future<Output = Result<Role, anyhow::Error>> + Send;
    fn get_all_service_users(&self, bearer: &Authorization<Bearer>) -> impl Future<Output = Result<Vec<ServiceUser>, anyhow::Error>> + Send;
    fn create_service_user(&self, bearer: &Authorization<Bearer>, name: String, role_id: RoleId) -> impl Future<Output = Result<ServiceUser, anyhow::Error>> + Send;
    fn set_service_user_role(&self, bearer: &Authorization<Bearer>, service_user_id: UserId, role_id: RoleId) -> impl Future<Output = Result<ServiceUser, anyhow::Error>> + Send;
    fn delete_service_user(&self, bearer: &Authorization<Bearer>, service_user_id: UserId) -> impl Future<Output = Result<(), anyhow::Error>> + Send;
    fn get_all_service_tokens(&self, bearer: &Authorization<Bearer>) -> impl Future<Output = Result<Vec<ServiceToken>, anyhow::Error>> + Send;
    fn create_service_token(&self, bearer: &Authorization<Bearer>, service_user_id: UserId, name: String, expires_at: Option<Timestamp>) -> impl Future<Output = Result<CreatedServiceToken, anyhow::Error>> + Send;
    fn revoke_service_token(&self, bearer: &Authorization<Bearer>, service_token_id: ServiceTokenId) -> impl Future<Output = Result<(), anyhow::Error>> + Send;
    fn get_all_webhooks(&self, bearer: &Authorization<Bearer>) -> impl Future<Output = Result<Vec<Webhook>, anyhow::Error>> + Send;
    fn create_webhook(&self, bearer: &Authorization<Bearer>, settings: WebhookSettings) -> impl Future<Output = Result<Webhook, anyhow::Error>> + Send;
    fn update_webhook(&self, bearer: &Authorization<Bearer>, webhook_id: WebhookId, settings: WebhookSettings) -> impl Future<Output = Result<Webhook, anyhow::Error>> + Send;
    fn delete_webhook(&self, bearer: &Authorization<Bearer>, webhook_id: WebhookId) -> impl Future<Output = Result<(), anyhow::Error>> + Send;
    fn authorize_test_webhook(&self, bearer: &Authorization<Bearer>, webhook_id: WebhookId) -> impl Future<Output = Result<(Caller, Webhook), anyhow::Error>> + Send;
}